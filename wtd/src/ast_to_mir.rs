//! AST to MIR Lowering Module
//! This module translates the AST (annotated with semantic information) into MIR.
//! MIR (Mid-level Intermediate Representation) is used for:
//! - Non-Lexical Lifetimes (NLL) analysis
//! - Precise borrow checking
//! - Dataflow analysis
//!
//! DEPRECATED (Compatibility Mode): this is the legacy lowering path (kept
//! as the current authoritative implementation). The Arena path
//! (`arena_to_mir::ArenaToMir`) is the official target and will replace this
//! module once it can compile `compiler/combined_self_host.sha` in-process.
//! Maintenance-only; see `legacy_pipeline_reference.md`.
use crate::ast::*;
use crate::borrow_check;
use crate::closure_capture::{CaptureInfo, ClosureCaptureAnalyzer};
use crate::const_eval::{substitute_const_expr, ConstExpr};
use crate::drop_elaboration;
use crate::intern::InternPool;
use crate::mir::TypeId;
use crate::mir::*;
use crate::mir_optimize;
use crate::mir_type_check;
use crate::nll;
use crate::region_inference;
use crate::semantic::{EnumVariantInfo, ShahinType};
use crate::semantic_arena::SemanticArena;
use crate::source_manager::SourceSpan;
use crate::token::Token;
use std::collections::{HashMap, HashSet};

/// استخراج innermost type من أنواع generics
/// مثال: حاوية<عدد> -> عدد، Pair<حاوية<نص>, عدد> -> عدد
fn extract_innermost_type(ty: &ShahinType) -> ShahinType {
    match ty {
        ShahinType::Struct(_, fields) => {
            // إذا كان هناك حقل واحد، استخرج innermost type منه
            if let Some((_, first_field_type)) = fields.first() {
                return extract_innermost_type(first_field_type);
            }
            ty.clone()
        }
        ShahinType::Generic(_, params) => {
            // إذا كان هناك معامل واحد، استخرج innermost type منه
            if let Some(first_param) = params.first() {
                return extract_innermost_type(first_param);
            }
            ty.clone()
        }
        _ => ty.clone(),
    }
}

/// Context for AST-to-MIR lowering
pub struct AstToMir<'a> {
    /// Stack of maps from variable name to LocalId (for shadowing support)
    var_map_stack: Vec<HashMap<String, LocalId>>,
    /// Current function being lowered
    current_function: Option<MirFunction>,
    /// Next available LocalId
    next_local_id: usize,
    /// Semantic arena for canonical type lookup + registration (mutable)
    semantic: &'a mut SemanticArena,
    /// Intern pool for SymbolId ↔ String conversion (PR-E2.1)
    /// INV-16: Required for canonical type operations (E3.3)
    pool: *mut InternPool,
    /// D2-C2 (AO-OWNERSHIP-DROP-SCHEDULE-D1): locals declared DIRECTLY in each
    /// active block scope, parallel to `var_map_stack`.
    ///
    /// The block-exit sweep must destroy only the locals whose scope it is closing.
    /// The previous level-based range (`locals_before..locals_after`, i.e. every
    /// local created while the block was lowered) also captured locals of NESTED
    /// blocks, although those blocks already destroyed them at their own exit. That
    /// produced two ownership defects, both proven in`AO-OWNERSHIP-DROP-SCHEDULE-D1`:
    /// an unguarded `Drop` of a never-initialised slot when the enclosing block was
    /// a loop's exit block (reachable with zero iterations), and a duplicate
    /// destruction on every normal path.
    scope_locals: Vec<Vec<LocalId>>,
    /// D2-C3 (AO-OWNERSHIP-DROP-SCHEDULE-D1): locals for which a *scope-exit*
    /// `Drop` was already emitted by `lower_block_statement`.
    ///
    /// `drop_all_active_locals` sweeps every local created so far, which is the
    /// right thing for locals whose scope-exit sweep was SKIPPED (a hard-terminated
    /// block: `ارجع`/`رمّ`), and the wrong thing for locals that were already
    /// destroyed by their own scope's sweep: at a function's implicit return the
    /// sweep is reachable from a loop's exit block, so re-destroying a loop-body
    /// local there is a drop of a never-initialised slot on the zero-iteration path.
    scope_dropped: HashSet<LocalId>,
    /// Set of locals that have been moved (to avoid double drop)
    moved_locals: HashSet<LocalId>,
    /// Locals definitely moved on every path reaching the current AST point.
    /// Kept separate from `moved_locals`, whose conservative may-move role is
    /// needed by drop scheduling.
    definitely_moved_locals: HashSet<LocalId>,
    /// Move data for field-level partial move tracking
    move_data: MoveData,
    /// CONTRACT-133 (#133, decisions D-6/D-8): stores through a reference,
    /// recorded as FACTS while lowering. This route used to emit no ownership
    /// verdict at all for `*س = 9` through a `&عدد` parameter, so the same
    /// program the arena route refused was compiled and run here. Lowering now
    /// records the fact on both routes and `OwnershipForward` decides.
    deref_store_facts: Vec<crate::mir::MirDerefStoreFact>,
    /// Required instantiations for monomorphization: اسم الدالة -> قائمة الأنواع
    pub required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>,
    /// Generic function statements: اسم الدالة -> AST
    pub generic_functions: HashMap<String, &'a FunctionStatement>,
    /// Generic struct methods: اسم الهيكل_اسم الطريقة -> (Statement, BaseName)
    pub generic_methods: HashMap<String, (&'a StructMethod, String)>,
    /// Struct definitions for on-the-fly specialization: struct_name -> fields
    struct_definitions: HashMap<String, Vec<(String, ShahinType)>>,
    /// Mapping from TypeVar ID to concrete type during monomorphization
    type_mapping: HashMap<usize, ShahinType>,
    /// Current generic parameter names -> Concrete types (direct mapping for monomorphization)
    current_generic_params: HashMap<String, ShahinType>,
    /// Ownership and NLL errors collected during lowering
    pub diagnostics: crate::diagnostic_collector::DiagnosticCollector,
    /// Specialized function names: (generic_name, concrete_type_ids) -> specialized_name
    specialized_functions: HashMap<(String, Vec<TypeId>), String>,
    /// Function return types: function_name -> return_type (ShahinType)
    /// This is used to correctly infer return types when lowering call expressions
    function_return_types: HashMap<String, ShahinType>,
    /// Track variables that need cleanup (drop) when exception is thrown in try block
    /// These are the locals defined inside the current try block
    try_block_locals: HashSet<LocalId>,
    /// Whether we're currently inside a try block
    in_try_block: bool,
    /// Instantiated generic struct types from semantic analysis (type_name -> ShahinType)
    /// These have proper field types with substitutions already done
    instantiated_struct_types: HashMap<String, ShahinType>,
    /// Try-catch info: (catch_block, cleanup_block, merge_block) for the enclosing try-catch
    /// This is used by throw expressions to know where to go
    try_catch_info: Option<(BlockId, BlockId, BlockId, LocalId)>,
    /// Closure functions to be added to the final functions list
    pub closure_functions: Vec<MirFunction>,
    /// Counter for unique closure function names
    closure_counter: usize,
    /// Map from variable name to closure function name
    /// This is used to track which variables hold closures
    closure_var_map: HashMap<String, (String, Vec<(String, CaptureMode)>)>,
    /// Receiver kinds for methods: "StructName#methodName" -> Option<Receiver>
    /// Used by lower_method_call to determine if receiver should be &mut, &, or by-value
    method_receiver_kinds: HashMap<String, Option<crate::ast::Receiver>>,
    /// Stack of (break_target, continue_target) for loop nesting
    /// Used by break/continue statements to know where to jump
    loop_target_stack: Vec<(BlockId, BlockId)>,
    /// D2-C3 (AO-OWNERSHIP-DROP-SCHEDULE-D1): for each active loop, the
    /// `scope_locals` depth at which its BODY scope begins.
    ///
    /// `اكسر` / `أكمل` leave the body scope, so they must destroy that scope's owned
    /// locals **at the jump**. Without this every `break` out of a loop that declares
    /// an owned local leaks the value: the loop-exit block cannot do it (on the
    /// zero-iteration path the local was never initialised, which is exactly the
    /// `DBLFREE-R3` false reject this package removes).
    loop_scope_base: Vec<usize>,
    /// D3-A (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 4): the place a DIRECT call
    /// initializer must write its result into, when the binding can be the call's
    /// destination itself. Set by `lower_variable` immediately before lowering a
    /// `CallExpression` initializer and CONSUMED (taken) by `lower_call_expression`,
    /// so a nested call inside the argument list can never steal it.
    call_dest_hint: Option<Place>,
    /// `AO-LEGACY-OPTION-INSTANCE-UNRESOLVED-01`: the declared type of an
    /// assignment destination while its right-hand side is being lowered.
    ///
    /// `ر = فشل("خطأ")` carries no annotation on the constructor node, and the
    /// assignment host offers no destination place to the constructor (the
    /// aggregate is built into a temporary and then stored). The destination
    /// binding's declared type is the only place the two payload types are
    /// written down, so it is published here for exactly the duration of the
    /// right-hand side and read by the constructor lowering as a declared-type
    /// source ahead of the enclosing function's return type.
    assign_type_hint: Option<ShahinType>,
    /// Names of extern (FFI) functions that borrow rather than move non-Copy arguments.
    /// Populated during the first pass from ExternStatement AST nodes.
    known_extern_functions: HashSet<String>,
    /// D2-C1 (AO-OWNERSHIP-DROP-SCHEDULE-D1): did the statement/block that was just
    /// lowered hard-terminate (`ارجع` / `رمّ` / `اكسر` / `أكمل`)?
    ///
    /// `lower_statement` and `lower_block_statement` return the block the caller
    /// should *continue* in. When the just-lowered construct hard-terminated there
    /// is no continuation: both return the construct's **jump target** instead
    /// (`lower_statement` returns `break_target`, and `lower_block_statement`
    /// propagates that). A caller that treats that block as a fallthrough
    /// continuation then appends its result assignment and **overwrites the jump
    /// target's own terminator**.
    ///
    /// Proven end-to-end: `اذا (ش) { اكسر }` inside a loop made the `اكسر` jump to
    /// the loop-exit block, whose terminator the `اذا` had replaced with
    /// `Goto(<body continuation>)`; the "exit" then re-entered the body, so `اكسر`
    /// neither exited the loop nor let the function return (the same shape applied
    /// to a loop whose last body statement is `اكسر` replaced the exit's `Goto`
    /// with `Goto(<condition>)` -- an infinite loop). Every caller that writes into
    /// the returned block must consult this flag.
    last_block_terminated: bool,
    /// Did the block just lowered end in a trailing expression that produces a
    /// value (`{ 5 }`, `{ س + 1 }`, tail `اذا`/`طابق`), rather than in a
    /// statement or a terminated construct?
    ///
    /// `lower_block_statement` already lowers that expression and keeps its
    /// operand for `if`/`طابق` arms. Function and method lowering consume this
    /// flag to return the operand instead of fabricating a value; a void call in
    /// tail position does not set it (`expression_yields_value`).
    last_block_value_is_tail: bool,
    /// Is the block being lowered the BODY of a value-returning function/method,
    /// so its trailing expression is the function's return value?
    ///
    /// `lower_function`, `lower_struct_method`, `lower_impl_method` and
    /// `lower_trait_method` increment this around their body lowering;
    /// `lower_block_statement` reads it once for its own block and clears it for
    /// anything nested inside (a closure body, an `if` arm, a `طابق` arm is not
    /// the function's *return* position — it is still a value-escaping position,
    /// which is what `branch_value_host_depth` says). When set, the trailing
    /// expression is lowered through the same consuming door as `ارجع <expr>`, so
    /// a non-`Copy` tail local transfers instead of being destroyed at scope exit.
    tail_return_host_depth: usize,
    /// Is the expression currently being lowered a **value host** — a result a
    /// canonical transfer consumes (`ارجع`, a tail return, a `متغير` binding, an
    /// assignment, a struct field, a call argument)?
    ///
    /// `lower_consuming_expression` increments this for its whole subtree, so a
    /// nested `اذا` / `طابق` arm block sees that *its* trailing place leaves the
    /// arm's scope and lowers it through the same consuming door. Measured before
    /// this: an arm that bound an array and ended in it emitted `Drop(ص)` and
    /// only then `Assign(نتيجة, Copy(ص))` — the branch read memory its own arm
    /// had already released (the MIR checker reported it as `E40001`).
    branch_value_host_depth: usize,
    /// Did the last lowered body block refuse its tail as a return value because
    /// no canonical transfer backs it (`E40008` already reported)? The caller
    /// must not add the generic `E40006` missing-return diagnostic on top of the
    /// specific one it already has.
    last_block_tail_transfer_failed: bool,
}

/// P0-b: the resolved storage identity of an assignment target.
///
/// `Place` is an addressable slot in the frame (a local, or a field of one,
/// possibly reached through a pointer-backed local). `Element` is a slot
/// inside a runtime array container: its address is only obtainable through
/// the runtime, so it is carried as the array handle plus the index operand
/// until the final store decides between `shahin_array_set` (the element is
/// the target) and `shahin_array_element_*` (the target continues into the
/// element).
enum StoreTarget {
    Place {
        place: Place,
        ty: TypeId,
        /// SRP-01 Option A: when this place was reached through a runtime
        /// element handle, the chain is preserved until the final store so a
        /// `ProjectedFieldStoreFact` can carry it. `None` for every store that
        /// does not cross an element handle.
        origin: Option<ProjectedStoreOrigin>,
    },
    Element {
        array: Operand,
        index: Operand,
        ty: TypeId,
        /// True when `array` names an addressable place in the frame rather
        /// than a handle produced by an outer element access (nested
        /// container). Only the direct form is inside the shadow slice.
        container_is_addressable: bool,
    },
}

/// SRP-01 Option A: the producer side of a projected indexed field store,
/// captured while resolving `م[i].حقل` as an assignment target. Recorded as a
/// `ProjectedFieldStoreFact` once the final `Assign` lands.
#[derive(Clone)]
struct ProjectedStoreOrigin {
    producer_symbol: &'static str,
    container: Operand,
    container_is_addressable: bool,
    index: Operand,
    handle_local: LocalId,
    producer_block: BlockId,
    /// Non-empty when lowering already folded an unsupported shape into the
    /// destination (for example a dereference after the handle).
    chain_note: Option<String>,
}

impl<'a> AstToMir<'a> {
    /// Create a new AST-to-MIR converter
    pub fn new(semantic: &'a mut SemanticArena) -> Self {
        let pool_ptr = semantic.pool_mut_ptr();
        Self {
            var_map_stack: vec![HashMap::new()],
            scope_locals: vec![Vec::new()],
            scope_dropped: HashSet::new(),
            current_function: None,
            next_local_id: 0,
            semantic,
            pool: pool_ptr,
            moved_locals: HashSet::new(),
            definitely_moved_locals: HashSet::new(),
            move_data: MoveData::new(),
            deref_store_facts: Vec::new(),
            required_instantiations: HashMap::new(),
            generic_functions: HashMap::new(),
            generic_methods: HashMap::new(),
            type_mapping: HashMap::new(),
            current_generic_params: HashMap::new(),
            diagnostics: crate::diagnostic_collector::DiagnosticCollector::new(),
            specialized_functions: HashMap::new(),
            function_return_types: HashMap::new(),
            try_block_locals: HashSet::new(),
            in_try_block: false,
            try_catch_info: None,
            closure_functions: Vec::new(),
            closure_counter: 0,
            closure_var_map: HashMap::new(),
            instantiated_struct_types: HashMap::new(),
            struct_definitions: HashMap::new(),
            method_receiver_kinds: HashMap::new(),
            loop_target_stack: Vec::new(),
            loop_scope_base: Vec::new(),
            call_dest_hint: None,
            assign_type_hint: None,
            known_extern_functions: HashSet::new(),
            last_block_terminated: false,
            last_block_value_is_tail: false,
            tail_return_host_depth: 0,
            branch_value_host_depth: 0,
            last_block_tail_transfer_failed: false,
        }
    }

    fn pool_ref(&self) -> &InternPool {
        unsafe { &*self.pool }
    }

    // ── Facade: Access to SemanticArena ───────────────────────
    // ADR-017: AstToMir reads/writes type information through these methods
    // instead of calling self.semantic.* directly.

    /// Look up a ShahinType by TypeId. Reads from SemanticArena, falls back to TypeContext.
    /// INV-17: Asserts type is at least Frozen before read.
    pub fn type_of(&self, type_id: TypeId) -> Option<ShahinType> {
        self.semantic
            .require_state(type_id, crate::semantic_arena::RegistrationState::Frozen);
        self.semantic.type_id_to_shahin_type_opt(type_id)
    }

    /// Intern a ShahinType into TypeContext, returning its TypeId.
    /// E3.2-F: Intern a ShahinType. SemanticArena is THE authority.
    /// TC fallback retained only for cases where pool.lookup() fails (un-interned symbols).
    /// TODO: Remove TC fallback when pool access is refactored to &mut.
    pub fn intern_type(&mut self, ty: ShahinType) -> TypeId {
        self.semantic.shahin_type_to_type_id(&ty)
    }

    /// Look up TypeId by type name. Reads from SemanticArena, falls back to TypeContext.
    pub fn lookup_by_name(&self, name: &str) -> Option<TypeId> {
        self.semantic.lookup_type_id_by_name(name)
    }

    /// Get struct field names and types for a given TypeId.
    /// Reads from SemanticArena, falls back to TypeContext.
    /// INV-17: Asserts type is at least Frozen before read.
    pub fn struct_fields(&self, type_id: TypeId) -> Option<Vec<(String, ShahinType)>> {
        self.semantic
            .require_state(type_id, crate::semantic_arena::RegistrationState::Frozen);
        if let Some(kind) = self.semantic.lookup_type_by_id(type_id) {
            match kind {
                crate::semantic_arena::ArenaTypeKind::Struct(_sym, fields) => {
                    let field_pairs: Vec<(String, ShahinType)> = fields
                        .iter()
                        .map(|(fsym, ftid)| {
                            (
                                self.pool_ref().get(*fsym).to_string(),
                                self.semantic.type_id_to_shahin_type(*ftid),
                            )
                        })
                        .collect();
                    return Some(field_pairs);
                }
                _ => return None,
            }
        }
        None
    }

    /// Materialise `MirFunction::struct_layouts` from the semantic type
    /// registry for every struct type reachable from this function's locals.
    /// The ownership gate needs it to agree on field identity between the
    /// store side (`Projection::Field(FieldId)`) and the load side
    /// (`Rvalue::FieldAccess { field }`), which names fields textually. A type
    /// that is not a registered struct (primitive, generic, enum, unresolved)
    /// simply stays absent, so field-level judgement is withheld for it rather
    /// than guessed.
    fn attach_struct_layouts(&mut self, func: &mut MirFunction) {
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
            if self.semantic.registration_state(tid) < RegistrationState::Frozen {
                continue;
            }
            let Some(fields) = self.struct_fields(tid) else {
                // A pointer/reference to a struct carries that struct's field
                // layout: MIR projects `p.f` as `Projection::Field` on the
                // pointer local, exactly as it does for a struct value. Queue
                // the pointee so its own layout is materialised below.
                if let Some(ShahinType::Pointer(inner) | ShahinType::Ref(inner, _)) =
                    self.type_of(tid)
                {
                    let pointee = self.intern_type(*inner);
                    work.push(pointee);
                }
                continue;
            };
            if fields.is_empty() {
                continue;
            }
            let mut layout = Vec::with_capacity(fields.len());
            for (name, field_ty) in fields {
                let field_tid = self.intern_type(field_ty);
                layout.push((name, field_tid.0));
                work.push(field_tid);
            }
            func.struct_layouts.entry(tid.0).or_insert(layout);
        }
        // Second pass: the pointer type id itself shares the pointee layout, so
        // a `Projection::Field` rooted at `p: &Struct` resolves field identity
        // without the gate needing the type arena.
        let mut pointers: Vec<TypeId> = func.locals.iter().map(|l| l.ty).collect();
        while let Some(tid) = pointers.pop() {
            if func.struct_layouts.contains_key(&tid.0) {
                continue;
            }
            let Some(ShahinType::Pointer(inner) | ShahinType::Ref(inner, _)) = self.type_of(tid)
            else {
                continue;
            };
            let pointee = self.intern_type(*inner);
            if let Some(layout) = func.struct_layouts.get(&pointee.0).cloned() {
                func.struct_layouts.insert(tid.0, layout);
                pointers.push(pointee);
            }
        }
    }

    /// Record which parameters are references/pointers. The MIR projects
    /// `p.field` without an explicit `Deref`, so a consumer cannot otherwise
    /// tell a write THROUGH a parameter (into the caller's storage) from a
    /// write to a by-value local.
    fn attach_pointer_params(&self, func: &mut MirFunction) {
        func.pointer_params.clear();
        let count = func.param_count.min(func.locals.len());
        for index in 0..count {
            if matches!(
                self.type_of(func.locals[index].ty),
                Some(ShahinType::Pointer(_) | ShahinType::Ref(..))
            ) {
                func.pointer_params.push(index);
            }
        }
    }

    /// Get enum variant info for a given TypeId.
    /// Reads from SemanticArena, falls back to TypeContext.
    /// INV-17: Asserts type is at least Frozen before read.
    pub fn enum_variants(&self, type_id: TypeId) -> Option<Vec<crate::semantic::EnumVariantInfo>> {
        self.semantic
            .require_state(type_id, crate::semantic_arena::RegistrationState::Frozen);
        if let Some(kind) = self.semantic.lookup_type_by_id(type_id) {
            match kind {
                crate::semantic_arena::ArenaTypeKind::Enum(_sym, variants) => {
                    let shahin_variants: Vec<crate::semantic::EnumVariantInfo> = variants
                        .iter()
                        .map(|v| {
                            let vname = self.pool_ref().get(v.name).to_string();
                            let fields: Vec<(Option<String>, ShahinType)> = v
                                .fields
                                .iter()
                                .map(|(oname, ftid)| {
                                    let sname = oname.map(|s| self.pool_ref().get(s).to_string());
                                    (sname, self.semantic.type_id_to_shahin_type(*ftid))
                                })
                                .collect();
                            crate::semantic::EnumVariantInfo {
                                name: vname,
                                fields,
                                discriminant: v.discriminant,
                            }
                        })
                        .collect();
                    return Some(shahin_variants);
                }
                _ => return None,
            }
        }
        None
    }

    // ── End Facade ────────────────────────────────────────────

    /// Initialize the type context with struct definitions from semantic analysis
    pub fn init_struct_types(&mut self, struct_defs: &HashMap<String, Vec<(String, ShahinType)>>) {
        // Store struct definitions for on-the-fly specialization
        self.struct_definitions = struct_defs.clone();
        // Sort by name for deterministic TypeId ordering
        let mut sorted: Vec<(&String, &Vec<(String, ShahinType)>)> = struct_defs.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for (struct_name, fields) in &sorted {
            // Register the struct type with its fields (use original name as-is)
            self.intern_type(ShahinType::Struct(
                (*struct_name).clone(),
                (*fields).clone(),
            ));
        }
    }

    /// Initialize the type context with enum definitions from semantic analysis
    pub fn init_enum_types(&mut self, enum_defs: &HashMap<String, Vec<EnumVariantInfo>>) {
        // Sort by name for deterministic TypeId ordering
        let mut sorted: Vec<(&String, &Vec<EnumVariantInfo>)> = enum_defs.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for (enum_name, variants) in &sorted {
            // Register the enum type with its variants
            self.intern_type(ShahinType::Enum((*enum_name).clone(), (*variants).clone()));
        }
    }

    /// Initialize the type context with instantiated generic struct types
    pub fn init_instantiated_types(&mut self, instantiated_types: &HashMap<String, ShahinType>) {
        // Store for later lookup
        self.instantiated_struct_types = instantiated_types.clone();
        // Sort by name for deterministic TypeId ordering
        let mut sorted: Vec<(&String, &ShahinType)> = instantiated_types.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for (_type_name, shahin_type) in &sorted {
            // Register the instantiated struct type
            self.intern_type((*shahin_type).clone());
        }
    }

    /// Enter a new scope
    fn enter_scope(&mut self) {
        self.var_map_stack.push(HashMap::new());
        self.scope_locals.push(Vec::new());
    }

    /// Exit the current scope
    fn exit_scope(&mut self) {
        self.var_map_stack.pop();
        if self.scope_locals.len() > 1 {
            self.scope_locals.pop();
        }
    }

    /// Get all diagnostics collected during lowering
    pub fn diagnostics(&self) -> &crate::diagnostic_collector::DiagnosticCollector {
        &self.diagnostics
    }

    /// Check if there are any errors
    pub fn has_errors(&self) -> bool {
        self.diagnostics.has_errors()
    }

    // Legacy method for backward compatibility during transition
    pub fn errors(&self) -> Vec<String> {
        self.diagnostics
            .diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect()
    }

    fn emit_diagnostic(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        // MIR carries no source spans. A fabricated `0:0` claimed a source
        // position that does not exist, so the diagnostic carries none.
        let diagnostic = DiagnosticBuilder::new(error_codes::MIR_INVALID_BLOCK, message)
            .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
            .build();

        self.diagnostics.emit(diagnostic);
    }

    /// `AO-DIAG-CODE-OWNERSHIP-01` (B28-D): the NLL/borrow-check channel
    /// reports ownership conditions as plain strings. A dangling reference is
    /// an ownership condition with its own number; a structural MIR condition
    /// keeps `MIR_INVALID_BLOCK`. Everything else on this channel keeps its
    /// existing code (the frozen MIR/NLL contract pinned by
    /// `ownsec_copy_move_authority` and `e1_dead_holder_terminal_rejection`).
    fn emit_nll_diagnostic(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};
        use crate::ownership_context::OwnershipDiagKind;

        let code = match OwnershipDiagKind::classify(&message) {
            OwnershipDiagKind::DanglingReference => error_codes::OWN_DANGLING_REFERENCE,
            OwnershipDiagKind::UseAfterMove => error_codes::OWN_USE_AFTER_MOVE,
            _ => error_codes::MIR_INVALID_BLOCK,
        };
        let diagnostic = DiagnosticBuilder::new(code, message)
            .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
            .build();
        self.diagnostics.emit(diagnostic);
    }

    /// `AO-DIAG-CODE-OWNERSHIP-01` (B28-D): the array-append result aliases
    /// its target. That condition has its own code instead of borrowing the
    /// structural `MIR_INVALID_BLOCK` (`E40001`) that also means malformed MIR.
    fn emit_array_push_alias(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic = DiagnosticBuilder::new(error_codes::MIR_ARRAY_PUSH_ALIAS, message)
            .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
            .build();
        self.diagnostics.emit(diagnostic);
    }

    /// Report a non-Void function/method that can reach the end of its body
    /// without producing a value. MIR carries no source spans, so the
    /// diagnostic carries none rather than a fabricated position.
    fn emit_missing_return(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic = DiagnosticBuilder::new(error_codes::MIR_MISSING_RETURN, message)
            .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
            .build();

        self.diagnostics.emit(diagnostic);
    }

    /// Report a value-returning body whose trailing expression cannot be handed
    /// to the caller because this block still destroys it and no canonical
    /// transfer backs the return. The tail is not returned; the program is
    /// rejected rather than compiled with a dangling result.
    fn emit_tail_return_not_transferred(&mut self) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic = DiagnosticBuilder::new(
            error_codes::MIR_TAIL_RETURN_NOT_TRANSFERRED,
            "تعبير الذيل في دالةٍ تعلن نوع الإرجاع يسمّي محلياً تُتلفه هذه الكتلة عند خروج نطاقها، ولا توجد واقعة نقل canonical تغطي هذا الجسم؛ لم يُرجَع أي قيمة (إخلاء مغلق) لأن إرجاعه يعطي المُستدعي مقبضاً على ذاكرة يُطلقها المُستدعى".to_string(),
        )
        .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
        .build();

        self.diagnostics.emit(diagnostic);
    }

    /// Whether a lowered body may return its trailing expression: the canonical
    /// return type is materialised and is not `Void`.
    ///
    /// An omitted `->` is canonically `Void` (M1-ABI-AUTHORITY A.2) and an
    /// unresolved method signature leaves no return type at all, so neither gets
    /// a tail host — the value is destroyed at scope exit as before.
    fn declared_returns_value(&self, mir: &MirFunction) -> bool {
        mir.return_type
            .and_then(|tid| self.type_of(tid))
            .is_some_and(|ty| !matches!(ty, ShahinType::Void))
    }

    /// Report a method call whose callee signature no authority records.
    fn emit_unresolved_method_return(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic = DiagnosticBuilder::new(error_codes::MIR_UNRESOLVED_METHOD_RETURN, message)
            .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
            .build();

        self.diagnostics.emit(diagnostic);
    }

    /// Report a lowering invariant violation that `--force` must not override.
    fn emit_fatal_diagnostic(&mut self, message: String) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        // Same honesty rule as `emit_diagnostic`: an invariant failure has no
        // source position to point at, so it points at none.
        let diagnostic =
            DiagnosticBuilder::new(error_codes::MIR_UNSUPPORTED_ASSIGNMENT_TARGET, message)
                .with_note("هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية.")
                .build();

        self.diagnostics.emit_fatal(diagnostic);
    }

    /// Fail closed on an explicit borrow whose place the legacy MIR cannot
    /// name (`&م[i]`, `&*مؤشر`, a nested field path). Emitting nothing left a
    /// binding initialised from the borrow unassigned -- the slot was read
    /// through a null pointer at run time -- and returning the integer 0 in
    /// expression position silently changed the program. Both are capability
    /// gaps, not ownership verdicts, so no artifact is produced.
    fn emit_unsupported_borrow_place(&mut self, target: &dyn Expression, mutable: bool) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let any = target.as_any();
        let shape = if any.downcast_ref::<IndexExpression>().is_some() {
            "عنصر مصفوفة (م[i])"
        } else if any.downcast_ref::<FieldAccess>().is_some() {
            "مسار حقول متداخل"
        } else if any.downcast_ref::<DereferenceExpression>().is_some() {
            "إشارة غير مباشرة (*مؤشر)"
        } else {
            "تعبير لا يسمّي موضعاً"
        };
        let marker = if mutable { "&متحرك" } else { "&" };

        let diagnostic = DiagnosticBuilder::new(
            error_codes::MIR_UNSUPPORTED_BORROW_PLACE,
            format!(
                "AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01: استعارة {} من {} لا يمكن تسمية موضعها في MIR؛ الإنزال مُغلق ولم يُولَّد أي أثر",
                marker, shape
            ),
        )
        .with_note("الصيغ المدعومة اليوم هي &متغير و &هيكل.حقل و &م[i] لعنصرٍ مضمَّن (نص/عدد)؛ العنصر المركّب أو المتداخل يحتاج موضعاً مخدوماً في MIR (D-8).")
        .build();

        self.diagnostics.emit_fatal(diagnostic);
    }

    /// Report a use-after-move detected during lowering (before the MIR move
    /// fixpoint runs). Same condition, same code and wording family as the MIR
    /// detectors; the AST node's byte span cannot be rendered without a source
    /// map, so the diagnostic carries no span rather than a fabricated one.
    fn emit_use_after_move_during_lowering(
        &mut self,
        local: crate::mir::LocalId,
        mir: &MirFunction,
        detail: &str,
    ) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let subject = mir
            .locals
            .get(local)
            .and_then(|decl| decl.name.clone())
            .map(|name| format!("'{}'", name))
            .unwrap_or_else(|| format!("قيمة مؤقتة للمترجم (#{})", local));
        let diagnostic = DiagnosticBuilder::new(
            error_codes::OWN_USE_AFTER_MOVE,
            format!(
                "خطأ ملكية: استخدام متغير منقول (Moved Value) {} — {}",
                subject, detail
            ),
        )
        .with_note("اكتُشف أثناء خفض الشجرة إلى MIR؛ لا يُرفَق مدى موضعي في هذه المرحلة.")
        .build();

        self.diagnostics.emit(diagnostic);
    }

    /// Report a use-after-move found on MIR under the canonical ownership code.
    /// MIR has no source spans, so the diagnostic carries none rather than a
    /// fabricated `0..0`, and its note says the positions are MIR positions.
    fn emit_move_violation(&mut self, violation: crate::nll::MoveViolation) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic =
            DiagnosticBuilder::new(error_codes::OWN_USE_AFTER_MOVE, violation.message_ar())
                .with_note("الموضع المذكور موضع في MIR (كتلة/تعليمة) لأن MIR لا يحمل مواضع مصدرية.")
                .build();

        self.diagnostics.emit(diagnostic);
    }

    /// Define a variable in the current scope
    fn define_var(&mut self, name: String, id: LocalId) {
        if let Some(current_scope) = self.var_map_stack.last_mut() {
            current_scope.insert(name, id);
        }
        if let Some(scope) = self.scope_locals.last_mut() {
            scope.push(id);
        }
    }

    /// Redefine a variable (update its local_id) - used when a variable's type changes
    fn redefine_var(&mut self, name: String, id: LocalId) {
        // Search from innermost to outermost scope and update
        for scope in self.var_map_stack.iter_mut().rev() {
            if scope.contains_key(&name) {
                scope.insert(name, id);
                return;
            }
        }
        // If not found, just define it in the current scope
        if let Some(current_scope) = self.var_map_stack.last_mut() {
            current_scope.insert(name, id);
        }
    }

    /// Look up a variable in the scope stack (from innermost to outermost)
    fn lookup_var(&self, name: &str) -> Option<LocalId> {
        for scope in self.var_map_stack.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some(id);
            }
        }
        None
    }

    /// Reset scopes and move tracking (usually called at function start)
    fn reset_scopes(&mut self) {
        self.var_map_stack = vec![HashMap::new()];
        self.scope_locals = vec![Vec::new()];
        self.scope_dropped.clear();
        self.loop_scope_base.clear();
        self.moved_locals.clear();
        self.definitely_moved_locals.clear();
        self.move_data = MoveData::new();
    }

    /// Register a borrow in the MIR function's borrows list.
    /// This is CRITICAL for NLL validation to work - without this,
    /// the borrow checker cannot detect conflicts, dangling references, etc.
    ///
    /// AO-OWNERSHIP-SECURITY (Path B): when the borrow is a source `&x`
    /// expression, `borrow_span` carries its `SourceSpan`; the emitted
    /// `BorrowData` is then anchored to the canonical `BorrowFact` materialized
    /// for that span (`borrow_fact_for_span`). Non-source borrows (method
    /// receivers, temporaries) are registered through
    /// `register_implicit_borrow`: they carry no provenance and are marked
    /// `BorrowOrigin::ImplicitReceiver` so the Gate can tell a synthesised
    /// execution borrow apart from a source promise.
    fn register_borrow(
        &self,
        mir: &mut MirFunction,
        kind: BorrowKind,
        place: Place,
        block: BlockId,
        stmt_idx: usize,
        borrow_span: Option<&crate::source_manager::SourceSpan>,
    ) -> BorrowId {
        let fact = borrow_span.and_then(|span| self.semantic.borrow_fact_for_source_span(span));
        mir.add_borrow(BorrowData {
            place,
            kind,
            region: 0,
            location: Location {
                block,
                statement: stmt_idx,
            },
            fact,
            origin: BorrowOrigin::Source,
        })
    }

    /// Register a borrow lowering synthesised without a source borrow
    /// expression (an instance method's receiver). There is no `&place` in the
    /// program, so no canonical `BorrowFact` exists or may be fabricated; the
    /// row is marked `ImplicitReceiver` and stays fully graded by NLL and
    /// move-while-borrowed.
    fn register_implicit_borrow(
        &self,
        mir: &mut MirFunction,
        kind: BorrowKind,
        place: Place,
        block: BlockId,
        stmt_idx: usize,
    ) -> BorrowId {
        mir.add_borrow(BorrowData {
            place,
            kind,
            region: 0,
            location: Location {
                block,
                statement: stmt_idx,
            },
            fact: None,
            origin: BorrowOrigin::ImplicitReceiver,
        })
    }

    /// Generate MIR from a program
    pub fn generate_mir(&mut self, program: &'a Program) -> Vec<MirFunction> {
        let mut functions = Vec::new();

        // FIRST PASS: Only collect function signatures (including generic templates)
        // Don't lower function bodies yet - we need specialized_functions first
        for stmt in &program.statements {
            let any = stmt.as_any();
            if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
                // Register struct types
                let mut fields: Vec<(String, ShahinType)> = Vec::new();
                for field in &struct_stmt.fields {
                    fields.push((
                        field.name.value.clone(),
                        self.resolve_type_identifier(&field.field_type),
                    ));
                }
                let struct_type = ShahinType::Struct(struct_stmt.name.value.clone(), fields);
                self.intern_type(struct_type);

                for method_any in &struct_stmt.methods {
                    if let Some(method) = (**method_any).as_any().downcast_ref::<StructMethod>() {
                        // Normalize struct name: replace ه (U+0647) with ة (U+0629)
                        let normalized_struct =
                            struct_stmt.name.value.replace('\u{0647}', "\u{0629}");
                        let key = format!("{}#{}", normalized_struct, method.name.value);

                        // Store receiver kind for lower_method_call lookup
                        self.method_receiver_kinds
                            .insert(key.clone(), method.receiver.clone());

                        if struct_stmt.type_params.is_empty() {
                            // Non-generic method - we'll process in a separate pass
                        } else if Self::method_uses_type_params(method, &struct_stmt.type_params) {
                            // Method references struct's type params - store as generic template
                            self.generic_methods
                                .insert(key, (method, normalized_struct));
                        } else {
                            // Method doesn't use struct's type params - lower directly
                        }
                    } else if let Some(method) =
                        (**method_any).as_any().downcast_ref::<FunctionStatement>()
                    {
                        // Function-style methods inside a struct use no implicit
                        // receiver unless their first parameter explicitly names it.
                        let receiver = method
                            .parameters
                            .first()
                            .filter(|p| {
                                p.name.value == "\u{0630}\u{627}\u{62a}"
                                    || p.name.value == "\u{647}\u{630}\u{627}"
                            })
                            .map(|p| {
                                let annotation =
                                    p.param_type.as_ref().map(|t| t.value.trim()).unwrap_or("");
                                Some(
                                    if annotation.starts_with("&mut ")
                                        || annotation
                                            .starts_with("&\u{645}\u{62a}\u{62d}\u{631}\u{643} ")
                                    {
                                        crate::ast::Receiver::SelfMutRef
                                    } else if annotation.starts_with('&') {
                                        crate::ast::Receiver::SelfRef
                                    } else {
                                        crate::ast::Receiver::SelfValue
                                    },
                                )
                            })
                            .unwrap_or(None);
                        let normalized_struct =
                            struct_stmt.name.value.replace('\u{0647}', "\u{0629}");
                        self.method_receiver_kinds.insert(
                            format!("{}#{}", normalized_struct, method.name.value),
                            receiver,
                        );
                    }
                }
            } else if let Some(func) = any.downcast_ref::<FunctionStatement>() {
                if func.type_params.is_empty() {
                    // Pre-register the semantic return type before lowering
                    // any body, so calls to later declarations see the same
                    // ABI type as calls to earlier ones. The semantic analyzer
                    // commits inferred value-return types and keeps truly void
                    // functions as Void.
                    let ret_ty = func
                        .return_type
                        .as_ref()
                        .map(|return_type| {
                            self.prefer_resolved_return_type(
                                self.resolve_type_identifier(return_type),
                                &func.name.value,
                            )
                        })
                        .or_else(|| {
                            self.semantic
                                .lookup_function_return_type_legacy(&func.name.value)
                        })
                        .unwrap_or(ShahinType::Void);
                    self.function_return_types
                        .insert(func.name.value.clone(), ret_ty.clone());
                    self.function_return_types
                        .insert(get_c_runtime_name(&func.name.value), ret_ty);
                    // Non-generic function - we'll process in a separate pass
                } else {
                    // Store as generic template
                    self.generic_functions.insert(func.name.value.clone(), func);
                }
            }
        }

        // SECOND PASS: Pre-compute specialized function names
        // This must happen AFTER generic_functions is populated
        use crate::name_sanitizer::NameSanitizer;
        // Collect data first to avoid borrow conflicts with self.intern_type()
        let required_snapshot: Vec<(String, Vec<Vec<ShahinType>>)> = self
            .required_instantiations
            .iter()
            .filter(|(name, _)| self.generic_functions.contains_key(*name))
            .map(|(name, insts)| (name.clone(), insts.iter().cloned().collect()))
            .collect();
        for (func_name, inst_sets) in &required_snapshot {
            let sanitized_name = NameSanitizer::sanitize(func_name);

            for concrete_types in inst_sets {
                let mut type_ids: Vec<TypeId> = Vec::new();
                for ct in concrete_types {
                    let tid = self.intern_type(ct.clone());
                    type_ids.push(tid);
                }

                // Generate the specialized name - use SANITIZED type names
                let mut specialized_name = sanitized_name.clone();
                for ct in concrete_types {
                    specialized_name.push_str("__");
                    let type_name: String = match ct {
                        ShahinType::Number => "x64ax639x62f".to_string(), // عدد
                        ShahinType::Str => "x646x635x625".to_string(),    // نص
                        ShahinType::Boolean => "x645x644x".to_string(),   // منطقي
                        ShahinType::Float => "x639xx648x62f".to_string(), // عشري
                        _ => NameSanitizer::sanitize(&ct.string()).replace("w_", ""),
                    };
                    specialized_name.push_str(&type_name);
                }
                let key = (sanitized_name.clone(), type_ids);
                self.specialized_functions.insert(key, specialized_name);
            }
        }

        // THIRD PASS: Now lower all function bodies
        // At this point, specialized_functions is populated so calls can find the right function
        let mut has_top_level_statements = false;
        let mut top_level_statement_indices: Vec<usize> = Vec::new();

        for (idx, stmt) in program.statements.iter().enumerate() {
            let any = stmt.as_any();
            if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
                for method_any in &struct_stmt.methods {
                    if let Some(method) = (**method_any).as_any().downcast_ref::<StructMethod>() {
                        if struct_stmt.type_params.is_empty()
                            || !Self::method_uses_type_params(method, &struct_stmt.type_params)
                        {
                            let mir_func =
                                self.lower_struct_method(method, &struct_stmt.name.value);
                            functions.push(mir_func);
                        }
                        // Generic methods that use type params handled in monomorphization pass
                    }
                }
            } else if let Some(impl_stmt) = any.downcast_ref::<ImplStatement>() {
                // For impl blocks, process each method as a regular function
                for method_stmt in &impl_stmt.methods {
                    if let Some(func) = method_stmt.as_any().downcast_ref::<FunctionStatement>() {
                        let mir_func = self.lower_impl_method(func, &impl_stmt.struct_name.value);
                        functions.push(mir_func);
                    }
                }
            } else if let Some(impl_trait_stmt) = any.downcast_ref::<ImplTraitStatement>() {
                // For trait implementations: تطبيق TraitName StructName { ... }
                // impl_trait_stmt.trait_name = trait name (e.g., "قابل_للطباعة")
                // impl_trait_stmt.struct_name = struct name (e.g., "نقطة")
                for method_stmt in &impl_trait_stmt.methods {
                    if let Some(func) = method_stmt.as_any().downcast_ref::<FunctionStatement>() {
                        let mir_func = self.lower_trait_method(
                            func,
                            &impl_trait_stmt.trait_name.value, // trait name
                            &impl_trait_stmt.struct_name.value, // struct name
                        );
                        functions.push(mir_func);
                    }
                }
            } else if let Some(func) = any.downcast_ref::<FunctionStatement>() {
                if func.type_params.is_empty() {
                    let mir_func = self.lower_function(func);
                    functions.push(mir_func);
                }
                // Generic functions will be handled in the next pass
            } else if let Some(extern_stmt) = any.downcast_ref::<ExternStatement>() {
                let ret_type = extern_stmt
                    .return_type
                    .as_ref()
                    .map(|ty| self.resolve_type_identifier(ty))
                    // An extern with no return annotation is `void`, matching the
                    // semantic analyzer's registration and the C declaration.
                    // Defaulting to Number produced `call i64 @shahin_free`
                    // against `declare void @shahin_free`.
                    .unwrap_or(ShahinType::Void);
                let ir_name = self
                    .semantic
                    .pool()
                    .lookup(&extern_stmt.name.value)
                    .and_then(|sid| self.semantic.c_symbol_for(sid))
                    .map(|cs| self.semantic.pool().get(cs).to_string())
                    .unwrap_or_else(|| crate::ast_to_mir::get_c_runtime_name(&extern_stmt.name.value));
                self.function_return_types.insert(ir_name.clone(), ret_type.clone());
                // Keep a Shahin-name alias for any lookup that still uses it.
                if ir_name != extern_stmt.name.value {
                    self.function_return_types
                        .insert(extern_stmt.name.value.clone(), ret_type);
                }
                self.known_extern_functions
                    .insert(extern_stmt.name.value.clone());
            } else if any.downcast_ref::<VarStatement>().is_some()
                || any.downcast_ref::<ConstStatement>().is_some()
                || any.downcast_ref::<ExpressionStatement>().is_some()
                || any.downcast_ref::<PrintStatement>().is_some()
                || any.downcast_ref::<InputStatement>().is_some()
                || any.downcast_ref::<ForStatement>().is_some()
                || any.downcast_ref::<CForStatement>().is_some()
                || any.downcast_ref::<BlockStatement>().is_some()
                || any.downcast_ref::<ReturnStatement>().is_some()
                || any.downcast_ref::<UnsafeBlockStatement>().is_some()
            {
                has_top_level_statements = true;
                top_level_statement_indices.push(idx);
            }
        }

        // Create implicit main function from top-level statements
        // that are not function/struct/impl/trait/extern/enum/type-alias declarations
        if has_top_level_statements {
            let mir_func = self.lower_implicit_main(program, &top_level_statement_indices);
            functions.push(mir_func);
        }

        // FOURTH PASS: Monomorphization - generate specialized generic functions
        let req_inst = self.required_instantiations.clone();
        for (func_name, inst_set) in req_inst {
            for concrete_types in inst_set {
                if let Some(template) = self.generic_functions.get(&func_name) {
                    let mir_func = self.lower_specialized_function(*template, &concrete_types);
                    functions.push(mir_func);
                } else {
                    // Get values from HashMap in a separate scope to avoid borrow conflict
                    let method_key = func_name.clone();
                    if let Some((method_template, s_name)) = self.generic_methods.get(&method_key) {
                        let template = *method_template;
                        let struct_name = s_name.clone();
                        // Generic method instantiation
                        let mir_func =
                            self.lower_specialized_method(template, &struct_name, &concrete_types);
                        functions.push(mir_func);
                    } else {
                        // Method template not found - this is an error that should have been caught in semantic analysis
                        eprintln!(
                            "WARNING: Generic method template not found for '{}'",
                            func_name
                        );
                    }
                }
            }
        }

        // Validate NLL for each compiled function
        // Compute bool TypeId once for drop elaboration
        let bool_type = self.semantic.boolean_type();
        for func in &mut functions {
            // `مصفوفة_اضف` hands back the array it mutated: the result is a
            // borrow, not a new value. Reject value uses fail-closed and retire
            // the destructor of a discarded alias before any drop pass runs.
            let read_push_aliases = normalize_array_push_aliases(func);
            if !read_push_aliases.is_empty() {
                self.emit_array_push_alias(array_push_alias_diagnostic(func));
            }

            // Insert automatic Drop instructions at the last use of each variable
            nll::insert_automatic_drops(func, self.semantic);

            // Schedule destruction for values written into a parent local from
            // a guarded scope (the last-use walk cannot see those paths).
            // Elaboration prunes the site on any path that did not initialize it.
            nll::insert_escape_drops(func, self.semantic);

            // Drop Elaboration — convert drops to conditional based on init state
            let drop_errors = drop_elaboration::elaborate_drops(func, self.semantic, bool_type);
            for e in drop_errors {
                self.emit_diagnostic(e);
            }

            // (P0) The destruction schedule is deliberately NOT committed here.
            // This point lies *before* the second `elaborate_drops` (inside
            // `borrow_check` below) and before the PassManager, so records taken
            // here are stale (the OGA-DROP evidence-integrity defect, M-A). The
            // authoritative schedule-commit point `S*` is immediately after
            // `borrow_check` — see `commit_drop_schedule` below.

            // Field-level ownership metadata: the projection-aware ownership
            // validators below resolve `Rvalue::FieldAccess { field }` to a
            // field place through `struct_layouts`. Attach it here, before they
            // run — the schedule-commit prerequisite further down (line ~978)
            // is later than this, so attaching here satisfies both. Without
            // this, a read of a moved field through a call argument would be
            // invisible to the E30003 channel until the gate saw it.
            self.attach_struct_layouts(func);
            self.attach_pointer_params(func);

            // MIR Type Check — validate types on MIR
            let type_errors = mir_type_check::type_check_mir(func);
            for error in type_errors {
                self.emit_diagnostic(error);
            }

            // Validate NLL constraints
            let nll_errors = nll::validate_nll(func, self.semantic);
            // The NLL channel appends its suggestions to the message, so the
            // duplicate check compares the base wording before that suffix.
            let nll_reported: std::collections::HashSet<&str> = nll_errors
                .iter()
                .map(|e| e.split("\n  اقتراحات:").next().unwrap_or(e.as_str()))
                .collect();
            for error in &nll_errors {
                self.emit_nll_diagnostic(error.clone());
            }

            // Use-after-move: one detector, one code (E30003), one Arabic wording.
            for violation in nll::validate_move_violations(func) {
                self.emit_move_violation(violation);
            }

            // Region Inference — validate outlives constraints
            let region_errors = region_inference::validate_region_constraints(func, &func.borrows);
            for error in region_errors {
                self.emit_diagnostic(error);
            }

            // Unified Borrow Checker — comprehensive Rust-style ownership validation
            let bc_result = borrow_check::borrow_check(func, self.semantic, bool_type);
            for error in &bc_result.errors {
                // Borrow-check re-runs the Polonius engine. NLL already reported
                // the same condition with the same wording on this MIR; emitting
                // it again would duplicate one defect in the output.
                if nll_reported.contains(error.message.as_str()) {
                    continue;
                }
                self.emit_nll_diagnostic(error.message.clone());
            }

            // (P0) Authoritative schedule-commit point `S*`: immediately after
            // the final `elaborate_drops` (run by `borrow_check` above) and
            // before any optimization. Mint the stable `DropId` on every emitted
            // `Instruction::Drop` and commit the 1:1 destruction schedule. Later
            // transforms that remove a whole unreachable block retire the ids
            // they carry (`optimize_mir` below and the PassManager `dce`), never
            // silently.
            //
            // Field layouts must be attached BEFORE the commit: the commit
            // records the DESTROYED type of each place, and a projected drop's
            // destroyed type is a field of the base layout (a drop through a
            // reference base destroys the pointee field, not the reference).
            self.attach_struct_layouts(func);
            self.attach_pointer_params(func);
            func.commit_drop_schedule(self.semantic.number_type());
        }

        // Add closure functions to the final functions list
        // These were collected during expression lowering
        let closure_functions: Vec<_> = self.closure_functions.drain(..).collect();
        for mut closure_func in closure_functions {
            // Validate NLL for closure functions too
            let drop_errors =
                drop_elaboration::elaborate_drops(&mut closure_func, self.semantic, bool_type);
            for e in drop_errors {
                self.emit_diagnostic(e);
            }
            // Same early metadata attachment as ordinary functions: the
            // projection-aware E30003 channel needs field identity.
            self.attach_struct_layouts(&mut closure_func);
            self.attach_pointer_params(&mut closure_func);
            let type_errors = mir_type_check::type_check_mir(&closure_func);
            for error in type_errors {
                self.emit_diagnostic(error);
            }
            let nll_errors = nll::validate_nll(&mut closure_func, self.semantic);
            let nll_reported: std::collections::HashSet<&str> = nll_errors
                .iter()
                .map(|e| e.split("\n  اقتراحات:").next().unwrap_or(e.as_str()))
                .collect();
            for error in &nll_errors {
                self.emit_nll_diagnostic(error.clone());
            }
            for violation in nll::validate_move_violations(&closure_func) {
                self.emit_move_violation(violation);
            }
            let region_errors =
                region_inference::validate_region_constraints(&closure_func, &closure_func.borrows);
            for error in region_errors {
                self.emit_diagnostic(error);
            }

            // Unified Borrow Checker for closures too
            let bc_result = borrow_check::borrow_check(&mut closure_func, self.semantic, bool_type);
            for error in &bc_result.errors {
                if nll_reported.contains(error.message.as_str()) {
                    continue;
                }
                self.emit_nll_diagnostic(error.message.clone());
            }

            // (P0) Same authoritative commit point `S*` for closure functions,
            // with the same field-layout prerequisite as above.
            self.attach_struct_layouts(&mut closure_func);
            self.attach_pointer_params(&mut closure_func);
            closure_func.commit_drop_schedule(self.semantic.number_type());

            functions.push(closure_func);
        }

        // Field-level ownership metadata: the gate resolves `Field(FieldId)`
        // and `FieldAccess { field }` to the same field through this table.
        for func in &mut functions {
            self.attach_struct_layouts(func);
            self.attach_pointer_params(func);
        }

        functions
    }

    /// Lower a specialized version of a generic function
    fn lower_specialized_function(
        &mut self,
        func: &FunctionStatement,
        concrete_types: &[ShahinType],
    ) -> MirFunction {
        // Setup type mapping
        self.type_mapping.clear();
        self.current_generic_params.clear();

        for (i, tp) in func.type_params.iter().enumerate() {
            if i < concrete_types.len() {
                // Directly map parameter name to concrete type
                // This is the key fix: no more TypeVar ID mismatches!
                self.current_generic_params
                    .insert(tp.name.value.clone(), concrete_types[i].clone());
            }
        }

        let mut mir_func = self.lower_function(func);

        // Mangle name: func_name__T1_T2 - use same logic as SECOND PASS
        // Legacy mangling uses hex Arabic for backward compatibility.
        // SST for all NEW mangling work: crate::mangling (uses short codes like "ad", "ns").
        use crate::name_sanitizer::NameSanitizer;
        let mut specialized_name = NameSanitizer::sanitize(&func.name.value);
        for ct in concrete_types {
            specialized_name.push_str("__");
            // Use the same type name mapping as the SECOND PASS
            // Note: x639x62fx62f = "ت" (generic param), x64ax639x62f = "عدد" (number)
            let type_name: String = match ct {
                ShahinType::Number => "x64ax639x62f".to_string(), // عدد
                ShahinType::Str => "x646x635x625".to_string(),    // نص
                ShahinType::Boolean => "x645x644x".to_string(),   // منطقي
                ShahinType::Float => "x639xx648x62f".to_string(), // عشري
                _ => NameSanitizer::sanitize(&ct.string()).replace("w_", ""),
            };
            specialized_name.push_str(&type_name);
        }

        // Store the mapping so we can look it up when generating calls
        // Convert ShahinType to TypeId for the key
        let mut type_ids: Vec<TypeId> = Vec::new();
        for ct in concrete_types {
            let tid = self.intern_type(ct.clone());
            type_ids.push(tid);
        }
        let key = (func.name.value.clone(), type_ids);
        self.specialized_functions
            .insert(key, specialized_name.clone());

        mir_func.name = Some(specialized_name);

        self.type_mapping.clear();
        self.current_generic_params.clear();
        mir_func
    }

    /// Lower a specialized version of a generic method
    fn lower_specialized_method(
        &mut self,
        method: &StructMethod,
        struct_name: &str,
        concrete_types: &[ShahinType],
    ) -> MirFunction {
        // Setup type mapping (struct generic parameters)
        self.type_mapping.clear();
        self.current_generic_params.clear();

        // Note: We need the struct's type_params here.
        // For simplicity, assuming the method might have its own or uses struct's.
        // In a full implementation, we'd store the struct template too.

        let mut mir_func = self.lower_struct_method(method, struct_name);

        // Mangle name - use # separator to match semantic analyzer's required_instantiations key format
        let mut specialized_name = format!("{}#{}", struct_name, method.name.value);
        for ct in concrete_types {
            specialized_name.push_str("__");
            specialized_name.push_str(
                &ct.string()
                    .replace('<', "_")
                    .replace('>', "_")
                    .replace(' ', "")
                    .replace(',', "_"),
            );
        }
        mir_func.name = Some(specialized_name.clone());

        // Store the return type for this specialized method
        // This is needed for method call return type lookup
        if let Some(ret_type) = &method.return_type {
            let raw_return_type = self.resolve_type_identifier(ret_type);
            let specialized_return =
                self.specialize_type(raw_return_type, &std::collections::HashMap::new());
            // Use the IR name for lookup
            use crate::name_sanitizer::NameSanitizer;
            let ir_name = NameSanitizer::sanitize(&specialized_name);
            self.function_return_types
                .insert(ir_name, specialized_return);
        }

        self.type_mapping.clear();
        self.current_generic_params.clear();
        mir_func
    }

    /// Check if a method actually references any of the struct's type parameters
    /// in its signature (parameters + return type).
    fn method_uses_type_params(
        method: &StructMethod,
        type_params: &[crate::ast::TypeParameter],
    ) -> bool {
        if type_params.is_empty() {
            return false;
        }
        let param_names: Vec<&str> = type_params
            .iter()
            .map(|tp| tp.name.value.as_str())
            .collect();
        // Check parameter types
        for p in &method.parameters {
            if let Some(pt) = &p.param_type {
                if param_names.contains(&pt.value.as_str()) {
                    return true;
                }
            }
        }
        // Check return type
        if let Some(rt) = &method.return_type {
            if param_names.contains(&rt.value.as_str()) {
                return true;
            }
        }
        false
    }

    /// Terminate a method body that falls through.
    ///
    /// `lower_block_statement` returns the block the body ENDS in, which is not
    /// necessarily the entry block: a trailing call statement continues in a
    /// freshly created block. Leaving that block `Unreachable` makes codegen
    /// emit LLVM's `unreachable`, which traps at runtime after the call.
    /// `Return`'s value follows the declared return type: a void method returns
    /// no value; a value-returning method returns its trailing expression when
    /// the body has one, and otherwise keeps the legacy zero fall-through as the
    /// `--force` continuation value.
    fn finish_method_body(
        &mut self,
        mir: &mut MirFunction,
        end_block: BlockId,
        tail: Option<Operand>,
    ) {
        if !matches!(
            mir.blocks.get(end_block).map(|b| &b.terminator),
            Some(Terminator::Unreachable)
        ) {
            return;
        }
        // An all-arms-return `if` leaves an unreachable join block; its result
        // local was never assigned, so it cannot be the returned value.
        let tail = tail.filter(|_| Self::block_reachable_from_entry(mir, end_block));
        let return_ty = mir.return_type.and_then(|tid| self.type_of(tid));
        let is_void = return_ty
            .as_ref()
            .is_some_and(|ty| matches!(ty, ShahinType::Void));
        if let Some(tail) = tail {
            if is_void {
                self.drop_all_active_locals(mir, end_block, None);
            } else {
                self.drop_all_active_locals(mir, end_block, Some(&tail));
            }
            let value = if is_void { None } else { Some(tail) };
            if let Some(b) = mir.blocks.get_mut(end_block) {
                b.terminator = Terminator::Return { value };
            }
            return;
        }
        self.drop_all_active_locals(mir, end_block, None);
        // Same reachability rule as free functions: a join block left behind by
        // an all-arms-return `if` is not a fall-through. The value emitted for
        // a genuinely missing return is only the `--force` continuation value.
        // A tail the block refused to hand back already carries the specific
        // `E40008` diagnostic, so the generic missing-return report is not added.
        if !is_void
            && !self.last_block_tail_transfer_failed
            && Self::block_reachable_from_entry(mir, end_block)
        {
            self.emit_missing_return(format!(
                "الدالة '{}' تعلن نوع الإرجاع {:?} لكن جسمها لا يرجّع قيمة في كل المسارات",
                mir.name.as_deref().unwrap_or("<طريقة>"),
                return_ty
            ));
        }
        let value = if is_void {
            None
        } else {
            Some(Operand::Constant(
                self.semantic.number_type(),
                Constant::Int(0),
            ))
        };
        if let Some(b) = mir.blocks.get_mut(end_block) {
            b.terminator = Terminator::Return { value };
        }
    }

    /// Whether `target` is reachable from the function entry over the lowered
    /// CFG.
    ///
    /// `lower_block_statement` leaves its continuation block `Unreachable`, but
    /// that block is a real fall-through only if control can reach it: an
    /// `if` whose arms all return still leaves a join block behind. The
    /// terminator shape alone therefore cannot distinguish a missing return
    /// from a well-formed all-paths return.
    fn block_reachable_from_entry(mir: &MirFunction, target: BlockId) -> bool {
        if mir.blocks.is_empty() {
            return false;
        }
        let cfg = mir.build_cfg();
        let mut seen = vec![false; mir.blocks.len()];
        let mut stack = vec![mir.entry];
        while let Some(block) = stack.pop() {
            if block >= seen.len() || seen[block] {
                continue;
            }
            seen[block] = true;
            for &successor in cfg.successors(block) {
                if !seen.get(successor).copied().unwrap_or(true) {
                    stack.push(successor);
                }
            }
        }
        seen.get(target).copied().unwrap_or(false)
    }

    /// Whether a trailing expression produces a value a function may return.
    ///
    /// A call to a void function or void builtin yields no value, so it must
    /// not become a tail-return operand: the lowering would otherwise return
    /// whatever continuation operand the call happened to produce (a silent
    /// zero). Everything else — an `if`/`طابق` result, a constructor, an
    /// arithmetic expression — is a value.
    fn expression_yields_value(&mut self, expr: &dyn Expression, mir: &MirFunction) -> bool {
        let any = expr.as_any();
        if let Some(call) = any.downcast_ref::<CallExpression>() {
            if let Some(ident) = call.function.as_any().downcast_ref::<Identifier>() {
                let func_name = self
                    .semantic
                    .pool()
                    .lookup(&ident.value)
                    .and_then(|sid| self.semantic.c_symbol_for(sid))
                    .map(|cs| self.semantic.pool().get(cs).to_string())
                    .unwrap_or_else(|| get_c_runtime_name(&ident.value));
                if let Some(return_type) = self.function_return_types.get(&func_name) {
                    return !matches!(return_type, ShahinType::Void);
                }
                return crate::builtin_registry::builtin_return_type_name(&ident.value) != "void";
            }
        }
        if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            let receiver_tid = self.infer_type_from_expression(method_call.object.as_ref(), mir);
            let receiver_ty = self.type_of(receiver_tid).unwrap_or(ShahinType::Unknown);
            let inner = match &receiver_ty {
                ShahinType::Ref(inner, _) => inner.as_ref(),
                _ => &receiver_ty,
            };
            let (base_name, type_args) = match inner {
                ShahinType::Generic(name, params) => (Some(name.clone()), params.clone()),
                _ => (
                    self.get_struct_name(method_call.object.as_ref(), mir),
                    Vec::new(),
                ),
            };
            if let Some(base) = base_name {
                if let Some(ret) =
                    self.lookup_method_return_type(&base, &method_call.method.value, &type_args)
                {
                    return !matches!(ret, ShahinType::Void);
                }
            }
            return true;
        }
        let tail_tid = self.infer_type_from_expression(expr, mir);
        !matches!(self.type_of(tail_tid), Some(ShahinType::Void))
    }

    /// MIR/IR function name for a method call: `Struct#method__typeArgs`.
    ///
    /// Returns `(raw, sanitized)`. One formatter for lowering, call-site
    /// return-type lookup and expression type inference, so the name a call
    /// emits is the name its facts are keyed by.
    fn method_function_name(
        base_name: &str,
        method_name: &str,
        type_args: &[ShahinType],
    ) -> (String, String) {
        let mut raw = format!("{}#{}", base_name, method_name);
        for ct in type_args {
            raw.push_str("__");
            raw.push_str(
                &format!("{}", ct)
                    .replace('<', "_")
                    .replace('>', "_")
                    .replace(' ', "")
                    .replace(',', "_"),
            );
        }
        let sanitized = crate::name_sanitizer::NameSanitizer::sanitize(&raw);
        (raw, sanitized)
    }

    /// The canonical return type of a method call, or `None` when no authority
    /// records one. Shared by `lower_method_call` and
    /// `infer_type_from_expression` so a call destination and the binding slot
    /// receiving it can never be typed by different guesses.
    fn lookup_method_return_type(
        &self,
        base_name: &str,
        method_name: &str,
        type_args: &[ShahinType],
    ) -> Option<ShahinType> {
        let (raw_name, sanitized_name) =
            Self::method_function_name(base_name, method_name, type_args);
        self.function_return_types
            .get(&sanitized_name)
            .or_else(|| self.function_return_types.get(&raw_name))
            .cloned()
            .or_else(|| {
                self.semantic
                    .lookup_struct_method_legacy(
                        &base_name.replace('\u{0647}', "\u{0629}"),
                        method_name,
                    )
                    .map(|(_, ret)| ret)
            })
    }

    /// Lower a struct method to MIR
    fn lower_struct_method(&mut self, method: &StructMethod, struct_name: &str) -> MirFunction {
        let mut mir = MirFunction::new();

        // Normalize struct name to match semantic analyzer (ه -> ة)
        let normalized_struct = struct_name.replace('\u{0647}', "\u{0629}");

        // Generate method name: StructName#methodName (using normalized struct name)
        // Use # separator to match semantic analyzer and required_instantiations format
        let method_name = format!("{}#{}", normalized_struct, method.name.value);

        // Sanitize name for LLVM compatibility
        use crate::name_sanitizer::NameSanitizer;
        let ir_name = NameSanitizer::sanitize(&method_name);
        mir.name = Some(ir_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            eprintln!(
                "[BUILD] {}:{} name={:?} declared_ret={:?} params={}",
                file!(),
                line!() - 1,
                mir.name,
                method.return_type.as_ref().map(|t| t.value.clone()),
                mir.param_count
            );
        }

        // Calculate parameter count: receiver (1) + other parameters
        let receiver_count = if method.receiver.is_some() { 1 } else { 0 };
        mir.param_count = receiver_count + method.parameters.len();

        let entry = mir.add_block();
        mir.entry = entry;

        // Reset state for this method
        self.reset_scopes();
        self.next_local_id = 0;
        self.current_function = Some(mir.clone());

        // Add receiver as first parameter if present
        if method.receiver.is_some() {
            let local_id = self.next_local_id;
            self.next_local_id += 1;
            // Define both "???" and "???" as aliases for the receiver
            self.define_var("\u{0630}\u{0627}\u{062A}".to_string(), local_id);
            self.define_var("\u{0647}\u{0630}\u{0627}".to_string(), local_id);

            // The receiver is the struct's canonical type, i.e. the structural
            // TypeId the definition and every value of it share. A name-only
            // `Struct(name, [])` interns as a second identity with an empty
            // layout, and codegen then types the `self` slot differently from
            // both the caller's value and the body's field reads.
            let mut base_type = self
                .lookup_by_name(&normalized_struct)
                .and_then(|tid| self.type_of(tid))
                .unwrap_or(ShahinType::Struct(normalized_struct.clone(), Vec::new()));

            // Try to find the instantiated type with concrete field types
            // We need to look up by matching the struct name
            // Also check for the version with type parameters
            for (inst_name, inst_ty) in &self.instantiated_struct_types {
                // Check if this instantiated type matches our struct
                // Try both exact match and partial match
                let inst_base = inst_name.split('<').next().unwrap_or("").replace("_", "");
                let normalized_check = normalized_struct.replace("_", "");

                // Check: exact match, or inst contains struct name, or struct name contains inst base
                if inst_name == &normalized_struct
                    || inst_name.contains(&normalized_struct)
                    || (inst_base.contains(&normalized_check) && !inst_base.is_empty())
                {
                    // Found a match - use this instantiated type
                    base_type = inst_ty.clone();
                    break;
                }
            }

            if let Some(receiver) = &method.receiver {
                match receiver {
                    crate::ast::Receiver::SelfRef => {
                        base_type = ShahinType::Ref(Box::new(base_type), false);
                    }
                    crate::ast::Receiver::SelfMutRef => {
                        base_type = ShahinType::Ref(Box::new(base_type), true);
                    }
                    crate::ast::Receiver::SelfValue => {}
                }
            }
            let receiver_type = self.intern_type(base_type);
            mir.add_local(receiver_type, Mutability::Immutable, None);
        }

        // Add other parameters
        for param in &method.parameters {
            let local_id = self.next_local_id;
            self.next_local_id += 1;
            self.define_var(param.name.value.clone(), local_id);

            let param_raw_type = if let Some(ty_id) = &param.param_type {
                self.resolve_type_identifier(ty_id)
            } else {
                ShahinType::Number
            };
            let param_type = self.intern_type(
                self.specialize_type(param_raw_type, &std::collections::HashMap::new()),
            );
            mir.add_local(param_type, Mutability::Immutable, None);
        }

        // Add return type local (for return value)
        let return_type = match &method.return_type {
            Some(ret) => self.resolve_type_identifier(ret),
            None => ShahinType::Void,
        };
        let return_type = self.specialize_type(return_type, &std::collections::HashMap::new());
        // Set returns_struct flag for sret (struct return pointer) convention
        mir.returns_struct = matches!(return_type, ShahinType::Struct(_, _));
        // M1-ABI-AUTHORITY / A.2: the resolved canonical return type must be
        // materialised on the MirFunction. This used to be interned into a
        // throwaway binding, leaving closure/method definitions with no
        // canonical return type for mir_to_ir.
        mir.return_type = Some(self.intern_type(return_type));

        // Lower the method body statements. A non-Void method returns its
        // trailing expression, so the body block is the tail host.
        let returns_value = self.declared_returns_value(&mir);
        self.tail_return_host_depth += returns_value as usize;
        let (tail_op, end_block) = self.lower_block_statement(&method.body, &mut mir, entry);
        self.tail_return_host_depth -= returns_value as usize;
        let tail_value = if self.last_block_value_is_tail {
            Some(tail_op)
        } else {
            None
        };
        self.finish_method_body(&mut mir, end_block, tail_value);

        mir
    }

    /// Lower an impl method to MIR
    fn lower_impl_method(
        &mut self,
        func_stmt: &FunctionStatement,
        struct_name: &str,
    ) -> MirFunction {
        let mut mir = MirFunction::new();

        // Normalize struct name to match semantic analyzer (? -> ?)
        let normalized_struct = struct_name.replace('\u{0647}', "\u{0629}");

        // Generate method name: StructName#methodName (using normalized struct name)
        // Use # separator to match semantic analyzer and required_instantiations format
        let method_name = format!("{}#{}", normalized_struct, func_stmt.name.value);

        // Sanitize name for LLVM compatibility
        use crate::name_sanitizer::NameSanitizer;
        let ir_name = NameSanitizer::sanitize(&method_name);
        mir.name = Some(ir_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            eprintln!(
                "[BUILD] {}:{} name={:?} declared_ret={:?} params={}",
                file!(),
                line!() - 1,
                mir.name,
                func_stmt.return_type.as_ref().map(|t| t.value.clone()),
                mir.param_count
            );
        }

        // Calculate parameter count
        mir.param_count = func_stmt.parameters.len();

        let entry = mir.add_block();
        mir.entry = entry;

        // Reset state for this function
        self.reset_scopes();
        self.next_local_id = 0;
        self.current_function = Some(mir.clone());

        // Store receiver kind for method_receiver_kinds lookup
        let method_key = format!("{}#{}", normalized_struct, func_stmt.name.value);
        let mut detected_receiver: Option<crate::ast::Receiver> = None;

        // Add parameters as locals
        for (i, param) in func_stmt.parameters.iter().enumerate() {
            let local_id = self.next_local_id;
            self.next_local_id += 1;

            // First parameter '???' or '???' is the receiver
            let var_name = if i == 0
                && (param.name.value == "\u{0630}\u{0627}\u{062A}"
                    || param.name.value == "\u{0647}\u{0630}\u{0627}")
            {
                "\u{0630}\u{0627}\u{062A}".to_string() // Normalize to '???'
            } else {
                param.name.value.clone()
            };

            self.define_var(var_name.clone(), local_id);

            // Get parameter type
            let param_raw_type = if (param.name.value == "\u{0630}\u{0627}\u{062A}"
                || param.name.value == "\u{0647}\u{0630}\u{0627}")
                && i == 0
            {
                // Check if the type annotation indicates &mut self
                let is_mut_self = param.param_type.as_ref().map_or(false, |ty| {
                    let tv = ty.value.trim();
                    tv.starts_with("&mut ")
                        || tv.starts_with("&\u{0645}\u{062A}\u{062D}\u{0631}\u{0643} ")
                });
                let is_ref_self = param.param_type.as_ref().map_or(false, |ty| {
                    let tv = ty.value.trim();
                    tv.starts_with("&")
                });
                if is_mut_self {
                    detected_receiver = Some(crate::ast::Receiver::SelfMutRef);
                } else if is_ref_self {
                    detected_receiver = Some(crate::ast::Receiver::SelfRef);
                } else {
                    detected_receiver = Some(crate::ast::Receiver::SelfValue);
                }
                // The receiver is the struct's canonical type (fields included),
                // wrapped in a reference only when the declaration asks for one.
                // A by-value receiver declared as `&T` would receive an address
                // its callers never send.
                let struct_ty = self
                    .lookup_by_name(&normalized_struct)
                    .and_then(|tid| self.type_of(tid))
                    .unwrap_or(ShahinType::Struct(normalized_struct.clone(), Vec::new()));
                if is_ref_self {
                    ShahinType::Ref(Box::new(struct_ty), is_mut_self)
                } else {
                    struct_ty
                }
            } else if let Some(ty_id) = &param.param_type {
                let ty = self.resolve_type_identifier(ty_id);
                self.specialize_type(ty, &std::collections::HashMap::new())
            } else {
                ShahinType::Number
            };

            let param_type = self.intern_type(param_raw_type);
            mir.add_local(param_type, Mutability::Immutable, Some(var_name));
        }

        // Store detected receiver kind for method call lowering
        if let Some(receiver) = detected_receiver {
            self.method_receiver_kinds
                .insert(method_key, Some(receiver));
        }

        // Set returns_struct flag for sret (struct return pointer) convention, and record the
        // canonical return type (`AO-RUNTIME-SOUNDNESS-01` S4).
        //
        // Two of the three method-lowering paths computed the return type here and used it
        // ONLY for `returns_struct`, never storing it on the MirFunction. A method that came
        // through them reached code generation with `return_type: None`, where
        // `get_function_return_type` correctly refuses to guess and panics ("M1-ABI-AUTHORITY",
        // measured on `tests/features/test_auto_deref.sha`: exit 101 on an impl method
        // `نقطة#اجمع`). The type is now materialised exactly as the specialized path already
        // did: the declared type when present, otherwise `Void`.
        // The parser may leave an impl method's return annotation absent even
        // though semantic analysis has resolved its signature. Prefer the
        // declaration when present; otherwise use the SemanticArena method
        // registry. Never invent an ABI type when neither authority has one.
        let canonical_return = func_stmt
            .return_type
            .as_ref()
            .map(|ret| self.resolve_type_identifier(ret))
            .or_else(|| {
                self.semantic
                    .lookup_struct_method_legacy(&normalized_struct, &func_stmt.name.value)
                    .map(|(_, ret)| ret)
            });
        if let Some(return_type) = canonical_return.filter(|ty| !matches!(ty, ShahinType::Unknown))
        {
            let return_type = self.specialize_type(return_type, &std::collections::HashMap::new());
            mir.returns_struct = matches!(return_type, ShahinType::Struct(_, _));
            mir.return_type = Some(self.intern_type(return_type.clone()));
            self.function_return_types
                .insert(method_name.clone(), return_type.clone());
            self.function_return_types
                .insert(ir_name.clone(), return_type);
        }

        // Add function body to entry block. A non-Void method returns its
        // trailing expression, so the body block is the tail host.
        let returns_value = self.declared_returns_value(&mir);
        self.tail_return_host_depth += returns_value as usize;
        let (tail_op, end_block) = self.lower_block_statement(&func_stmt.body, &mut mir, entry);
        self.tail_return_host_depth -= returns_value as usize;
        let tail_value = if self.last_block_value_is_tail {
            Some(tail_op)
        } else {
            None
        };
        self.finish_method_body(&mut mir, end_block, tail_value);

        mir
    }

    /// Lower a trait method to MIR
    /// trait_name: the trait name (e.g., "????_???????")
    /// struct_name: the struct name (e.g., "????")
    fn lower_trait_method(
        &mut self,
        func_stmt: &FunctionStatement,
        _trait_name: &str,
        struct_name: &str,
    ) -> MirFunction {
        let mut mir = MirFunction::new();

        // Normalize struct name to match semantic analyzer (? -> ?)
        let normalized_struct = struct_name.replace('\u{0647}', "\u{0629}");

        // Generate method name: StructName#methodName (same as impl method)
        // This ensures the function name matches what lower_method_call generates
        let method_name = format!("{}#{}", normalized_struct, func_stmt.name.value);

        // Sanitize name for LLVM compatibility
        use crate::name_sanitizer::NameSanitizer;
        let ir_name = NameSanitizer::sanitize(&method_name);
        mir.name = Some(ir_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            eprintln!(
                "[BUILD] {}:{} name={:?} declared_ret={:?} params={}",
                file!(),
                line!() - 1,
                mir.name,
                func_stmt.return_type.as_ref().map(|t| t.value.clone()),
                mir.param_count
            );
        }

        // Calculate parameter count
        mir.param_count = func_stmt.parameters.len();

        let entry = mir.add_block();
        mir.entry = entry;

        // Reset state for this function
        self.reset_scopes();
        self.next_local_id = 0;
        self.current_function = Some(mir.clone());

        // Store receiver kind for method_receiver_kinds lookup
        let method_key = format!("{}#{}", normalized_struct, func_stmt.name.value);
        let mut detected_receiver: Option<crate::ast::Receiver> = None;

        // Add parameters as locals
        for (i, param) in func_stmt.parameters.iter().enumerate() {
            let local_id = self.next_local_id;
            self.next_local_id += 1;

            // First parameter '???' or '???' is the receiver
            let var_name = if i == 0
                && (param.name.value == "\u{0630}\u{0627}\u{062A}"
                    || param.name.value == "\u{0647}\u{0630}\u{0627}")
            {
                "\u{0630}\u{0627}\u{062A}".to_string() // Normalize to '???'
            } else {
                param.name.value.clone()
            };

            self.define_var(var_name.clone(), local_id);

            // Get parameter type
            let param_raw_type = if (param.name.value == "\u{0630}\u{0627}\u{062A}"
                || param.name.value == "\u{0647}\u{0630}\u{0627}")
                && i == 0
            {
                // Check if the type annotation indicates &mut self
                let is_mut_self = param.param_type.as_ref().map_or(false, |ty| {
                    let tv = ty.value.trim();
                    tv.starts_with("&mut ")
                        || tv.starts_with("&\u{0645}\u{062A}\u{062D}\u{0631}\u{0643} ")
                });
                let is_ref_self = param.param_type.as_ref().map_or(false, |ty| {
                    let tv = ty.value.trim();
                    tv.starts_with("&")
                });
                if is_mut_self {
                    detected_receiver = Some(crate::ast::Receiver::SelfMutRef);
                } else if is_ref_self {
                    detected_receiver = Some(crate::ast::Receiver::SelfRef);
                } else {
                    detected_receiver = Some(crate::ast::Receiver::SelfValue);
                }
                // The receiver is the struct's canonical type (fields included),
                // wrapped in a reference only when the declaration asks for one.
                // A by-value receiver declared as `&T` would receive an address
                // its callers never send.
                let struct_ty = self
                    .lookup_by_name(&normalized_struct)
                    .and_then(|tid| self.type_of(tid))
                    .unwrap_or(ShahinType::Struct(normalized_struct.clone(), Vec::new()));
                if is_ref_self {
                    ShahinType::Ref(Box::new(struct_ty), is_mut_self)
                } else {
                    struct_ty
                }
            } else if let Some(ty_id) = &param.param_type {
                let ty = self.resolve_type_identifier(ty_id);
                self.specialize_type(ty, &std::collections::HashMap::new())
            } else {
                ShahinType::Number
            };

            let param_type = self.intern_type(param_raw_type);
            mir.add_local(param_type, Mutability::Immutable, Some(var_name));
        }

        // Store detected receiver kind for method call lowering
        if let Some(receiver) = detected_receiver {
            self.method_receiver_kinds
                .insert(method_key, Some(receiver));
        }

        // Set returns_struct flag for sret (struct return pointer) convention, and record the
        // canonical return type (`AO-RUNTIME-SOUNDNESS-01` S4).
        //
        // Two of the three method-lowering paths computed the return type here and used it
        // ONLY for `returns_struct`, never storing it on the MirFunction. A method that came
        // through them reached code generation with `return_type: None`, where
        // `get_function_return_type` correctly refuses to guess and panics ("M1-ABI-AUTHORITY",
        // measured on `tests/features/test_auto_deref.sha`: exit 101 on an impl method
        // `نقطة#اجمع`). The type is now materialised exactly as the specialized path already
        // did: the declared type when present, otherwise `Void`.
        // Trait methods share the same canonical struct-method signature table
        // populated during semantic analysis. Resolve from it when the AST
        // declaration omits a return annotation; an absent signature stays
        // absent so codegen's ABI guard still fails closed.
        let canonical_return = func_stmt
            .return_type
            .as_ref()
            .map(|ret| self.resolve_type_identifier(ret))
            .or_else(|| {
                self.semantic
                    .lookup_struct_method_legacy(&normalized_struct, &func_stmt.name.value)
                    .map(|(_, ret)| ret)
            });
        if let Some(return_type) = canonical_return.filter(|ty| !matches!(ty, ShahinType::Unknown))
        {
            let return_type = self.specialize_type(return_type, &std::collections::HashMap::new());
            mir.returns_struct = matches!(return_type, ShahinType::Struct(_, _));
            mir.return_type = Some(self.intern_type(return_type.clone()));
            self.function_return_types
                .insert(method_name.clone(), return_type.clone());
            self.function_return_types
                .insert(ir_name.clone(), return_type);
        }

        // Add function body to entry block. A non-Void method returns its
        // trailing expression, so the body block is the tail host.
        let returns_value = self.declared_returns_value(&mir);
        self.tail_return_host_depth += returns_value as usize;
        let (tail_op, end_block) = self.lower_block_statement(&func_stmt.body, &mut mir, entry);
        self.tail_return_host_depth -= returns_value as usize;
        let tail_value = if self.last_block_value_is_tail {
            Some(tail_op)
        } else {
            None
        };
        self.finish_method_body(&mut mir, end_block, tail_value);

        mir
    }

    /// LEGACY TYPE ADAPTER — AST→MIR pipeline only.
    ///
    /// Resolve a type from an Identifier using canonical SemanticArena lookups.
    fn resolve_type_identifier(&self, ident: &Identifier) -> ShahinType {
        // First check if it's a generic parameter name - direct mapping to concrete type!
        if let Some(concrete) = self.current_generic_params.get(&ident.value) {
            return concrete.clone();
        }

        // Check for generic type syntax: Type<param1, param2, ...>
        let type_name = &ident.value;
        if let Some(start_idx) = type_name.find('<') {
            if let Some(end_idx) = type_name.rfind('>') {
                // First try to look up in instantiated_struct_types from semantic analysis
                // This has the correctly substituted field types!
                let normalized = type_name.replace('\u{0647}', "\u{0629}");
                if let Some(instantiated_type) = self.instantiated_struct_types.get(&normalized) {
                    return instantiated_type.clone();
                }
                // Also try original name
                if let Some(instantiated_type) = self.instantiated_struct_types.get(type_name) {
                    return instantiated_type.clone();
                }

                // Fall back to the original substitution logic
                let base_name = type_name[..start_idx].trim();
                let params_str = &type_name[start_idx + 1..end_idx];

                // Parse type parameters
                let mut params = Vec::new();
                let mut current_param = String::new();
                let mut depth = 0;

                for c in params_str.chars() {
                    match c {
                        '<' => {
                            depth += 1;
                            current_param.push(c);
                        }
                        '>' => {
                            depth -= 1;
                            current_param.push(c);
                        }
                        ',' if depth == 0 => {
                            // Parse this parameter - create identifier with Token::Identifier
                            let param_ident = Identifier {
                                token: Token::Identifier(current_param.trim().to_string()),
                                value: current_param.trim().to_string(),
                                span: SourceSpan::default(),
                            };
                            params.push(self.resolve_type_identifier(&param_ident));
                            current_param = String::new();
                        }
                        _ => current_param.push(c),
                    }
                }
                // Parse last parameter
                if !current_param.trim().is_empty() {
                    let param_ident = Identifier {
                        token: Token::Identifier(current_param.trim().to_string()),
                        value: current_param.trim().to_string(),
                        span: SourceSpan::default(),
                    };
                    params.push(self.resolve_type_identifier(&param_ident));
                }

                // Now look up the base type and create instantiated version
                let base_ident = Identifier {
                    token: Token::Identifier(base_name.to_string()),
                    value: base_name.to_string(),
                    span: SourceSpan::default(),
                };
                let base_type = self.resolve_type_identifier(&base_ident);

                // Builtin Option/Result annotations: `خيار<T>` / `نتيجه<T, E>`.
                // The base name is not a struct, so the code below returns it
                // WITHOUT the parameters — the annotation collapsed to the bare
                // base (or `Unknown`) and the binding was laid out as a
                // non-optional while its initializer produced the canonical
                // aggregate. A user type that happens to own the name wins:
                // only an UNREGISTERED base is the builtin family.
                let base_registered = self.lookup_by_name(base_name).is_some()
                    || self
                        .lookup_by_name(&base_name.replace('\u{0647}', "\u{0629}"))
                        .is_some();
                if !base_registered {
                    let base = crate::trait_checker::normalize_arabic_name(base_name);
                    match base.as_str() {
                        "خيار" | "اختياري" | "option" | "Optional" if params.len() == 1 =>
                        {
                            return ShahinType::Optional(Box::new(params.remove(0)));
                        }
                        "نتيجه" | "نتيجة" | "result" | "Result" if params.len() == 2 => {
                            let err = params.pop().unwrap();
                            let ok = params.pop().unwrap();
                            return ShahinType::Generic("نتيجه".to_string(), vec![ok, err]);
                        }
                        _ => {}
                    }
                }

                // `مؤشر<T>` names the pointee. Collapsing it to a bare
                // `مؤشر<فارغ>` erases the struct the program reaches through
                // the pointer, so field access and its layout would be unknown.
                if matches!(base_type, ShahinType::Pointer(_)) {
                    if let Some(pointee) = params.first() {
                        return ShahinType::Pointer(Box::new(pointee.clone()));
                    }
                }

                // `مصفوفة<T>` names the ELEMENT type. Without this arm the
                // annotation collapsed to `Array<Unknown>`, so a parameter
                // declared `مصفوفة<نص>` was a bare array handle and an indexed
                // read inside the callee typed its destination with the array
                // itself instead of the element.
                if matches!(base_type, ShahinType::Array(_, _)) {
                    if let Some(element) = params.first() {
                        return ShahinType::Array(Box::new(element.clone()), None);
                    }
                }

                // If base type is a struct with generic params, substitute them
                if let ShahinType::Struct(base_struct_name, base_fields) = base_type {
                    // Create a new struct type with substituted field types
                    let mut new_fields = Vec::new();
                    for (field_name, field_type) in base_fields {
                        // Substitute type parameters in the field type
                        let substituted =
                            self.substitute_type_params(&field_type, &params, base_name);
                        new_fields.push((field_name, substituted));
                    }
                    // Build the new type name with params
                    let param_names: Vec<String> = params.iter().map(|p| p.string()).collect();
                    let new_type_name = format!("{}<{}>", base_struct_name, param_names.join(", "));

                    // If new_fields is empty but we have params, the struct was a generic without fields
                    // Try to find the instantiated version in our map
                    if new_fields.is_empty() && !params.is_empty() {
                        // Look for a matching instantiated type
                        for (inst_name, inst_type) in &self.instantiated_struct_types {
                            if let ShahinType::Struct(_, inst_fields) = inst_type {
                                // Check if this matches our params
                                if inst_fields.len() == params.len() {
                                    return ShahinType::Struct(
                                        inst_name.clone(),
                                        inst_fields.clone(),
                                    );
                                }
                            }
                        }
                    }

                    return ShahinType::Struct(new_type_name, new_fields);
                }

                // Return the base type if not a struct
                return base_type;
            }
        }

        // Handle reference types (&TypeName -> Pointer)
        // Rule: All reference types are mapped to Pointer for LLVM IR compatibility.
        // The ShahinType::Ref variant is only used by SemanticAnalyzer for borrow checking.
        let type_str = ident.value.as_str();
        // Check for mutable reference: &? or &????? or &mut
        // AO-OWNERSHIP-SECURITY (pointer-ownership ruling): a borrow `&T`/`&mut T`
        // is a NON-OWNING reference and must be a distinct type (`Ref`). Previously
        // borrows were lowered to the raw pointer type, so the automatic-drop
        // inserter (`nll`) could not tell a borrow from an address value and the
        // backend released memory the borrow does not own (invalid free / double
        // free). `Pointer` is the raw `مؤشر` address value (spec 04_ownership.md
        // §3.6): Copy, aliases freely, and is never destroyed by the scope sweep;
        // owned storage is released explicitly through the allocator API.
        // AO-REF-MUT-PREFIX-SLICE-01 (see semantic/mod.rs string_to_type):
        // `&متحرك ` is 12 BYTES (`&`=1 + م=2 + ت=2 + ح=2 + ر=2 + ك=2 + space=1).
        // The old literals `"&????? "` (7 bytes) and `"&? "` (3 bytes) were
        // corruption artifacts — question marks standing in for lost Arabic
        // text — and slicing by them left a residue (`تحرك عدد`/`متحرك عدد`),
        // so the inner type failed to resolve and a MUTABLE borrow was
        // misclassified as shared, refusing every legal write through it.
        let mut_ref_prefix = format!("&{} ", "متحرك");
        if type_str.starts_with(&mut_ref_prefix) || type_str.starts_with("&mut ") {
            let is_mut = true;
            let inner_str = if type_str.starts_with(&mut_ref_prefix) {
                &type_str[mut_ref_prefix.len()..]
            } else {
                &type_str["&mut ".len()..]
            };
            let inner_ident = Identifier {
                token: ident.token.clone(),
                value: inner_str.to_string(),
                span: ident.span,
            };
            let inner_type = self.resolve_type_identifier(&inner_ident);
            return ShahinType::Ref(Box::new(inner_type), is_mut);
        }
        if let Some(inner) = type_str.strip_prefix('&') {
            let is_mut = inner.starts_with("mut ");
            let inner_ty_str = if is_mut {
                &inner["mut ".len()..]
            } else {
                inner
            };
            let inner_ident = Identifier {
                token: ident.token.clone(),
                value: inner_ty_str.to_string(),
                span: ident.span,
            };
            let inner_type = self.resolve_type_identifier(&inner_ident);
            return ShahinType::Ref(Box::new(inner_type), is_mut);
        }

        match type_str {
            "\u{0639}\u{062F}\u{062F}"
            | "Number"
            | "number"
            | "\u{0639}\u{062F}\u{062F}_\u{0635}\u{062D}\u{064A}\u{062D}"
            | "\u{0631}\u{0642}\u{0645}" => ShahinType::Number,
            "\u{0635}\u{062D}\u{064A}\u{062D}"
            | "Boolean"
            | "boolean"
            | "\u{0645}\u{0646}\u{0637}\u{0642}\u{064A}"
            | "bool" => ShahinType::Boolean,
            "\u{0646}\u{0635}" | "String" | "string" => ShahinType::Str,
            "\u{0641}\u{0627}\u{0635}\u{0644}"
            | "Float"
            | "float"
            | "\u{0639}\u{0634}\u{0631}\u{064A}" => ShahinType::Float,
            "\u{062D}\u{0631}\u{0641}" | "Char" | "char" => ShahinType::Char,
            "\u{0641}\u{0627}\u{0631}\u{063A}"
            | "\u{0641}\u{0631}\u{0627}\u{063A}"
            | "Void"
            | "void" => ShahinType::Void,
            "\u{0645}\u{0624}\u{0634}\u{0631}" | "Pointer" | "pointer" => {
                // Bare `مؤشر` lowers to Pointer(Byte), the arena identity.
                ShahinType::Pointer(Box::new(ShahinType::Byte))
            }
            "\u{0645}\u{0635}\u{0641}\u{0648}\u{0641}\u{0629}"
            | "\u{0645}\u{0635}\u{0641}\u{0648}\u{0641}\u{0647}"
            | "Array"
            | "array" => ShahinType::Array(Box::new(ShahinType::Unknown), None),
            _ => {
                // For custom types (structs, enums), look them up in the type context
                // Normalize the name (convert ه to ة)
                let normalized_name = ident.value.replace('\u{0647}', "\u{0629}");
                if let Some(type_id) = self.lookup_by_name(&normalized_name) {
                    if let Some(shahin_type) = self.type_of(type_id) {
                        return shahin_type.clone();
                    }
                }
                // Also try the original name without normalization
                if let Some(type_id) = self.lookup_by_name(&ident.value) {
                    if let Some(shahin_type) = self.type_of(type_id) {
                        return shahin_type.clone();
                    }
                }
                // Fall back to Unknown - will be resolved later
                ShahinType::Unknown
            }
        }
    }

    /// AO-LEGACY-OPTION-RETURN-ANNOT-01 (measured 2026-11-09): the annotation
    /// parser above (`resolve_type_identifier`) knows primitives, references,
    /// pointers, arrays and structs, but it has no arm for the builtin
    /// `خيار<T>` / `نتيجه<T, E>` families, so `-> خيار<عدد>` answers
    /// `Unknown`. `Unknown` is registered `is_drop` in the type table, and the
    /// semantic analyzer had ALREADY resolved the same annotation correctly
    /// (`string_to_type` has the option/result/alias arms; measured:
    /// `ابحث_عمر -> Optional(Number)`). Publishing this lowering's `Unknown`
    /// over that answer typed every call destination as a drop-owning local
    /// that is never dropped, so the terminal gate refused two legal capstones
    /// (`capstone1_opt_some_30`, `capstone_e19_06_full`:
    /// `OGA-DROP-MISSING-DROP ... type id 11, registered is_drop`).
    ///
    /// When this lowering cannot resolve an EXPLICIT annotation, take the
    /// analyzer's resolved signature instead of inventing `Unknown`; a concrete
    /// annotation keeps authority exactly as before. If the analyzer also has
    /// nothing concrete, the old `Unknown` answer is preserved.
    fn prefer_resolved_return_type(&self, resolved: ShahinType, name: &str) -> ShahinType {
        if matches!(resolved, ShahinType::Unknown) {
            if let Some(from_registry) = self.semantic.lookup_function_return_type_legacy(name) {
                if !matches!(from_registry, ShahinType::Unknown) {
                    return from_registry;
                }
            }
        }
        resolved
    }

    /// `AO-LEGACY-OPTION-INSTANCE-UNRESOLVED-01`: the concrete type spelling
    /// used inside a builtin `خيار<T>` / `نتيجه<T, E>` instance name.
    ///
    /// `mir_to_ir` resolves `enum_<base><args>` by parsing those argument
    /// spellings back to `ShahinType`s (`resolve_canonical_by_struct_name`).
    /// The vocabulary has to agree in both directions, so this is the exact
    /// inverse of that table: `عدد`, `نص`, `منطقي`, `عائم`, `حرف`, `بايت`, and
    /// a struct's own name. `None` means the payload has no concrete name yet,
    /// and the caller must fail closed rather than guess a layout.
    fn concrete_type_spelling(&self, ty: &ShahinType) -> Option<String> {
        match ty {
            ShahinType::Number | ShahinType::Int64 | ShahinType::Int32 => Some("عدد".to_string()),
            ShahinType::Str => Some("نص".to_string()),
            ShahinType::Boolean => Some("منطقي".to_string()),
            ShahinType::Float | ShahinType::Float64 | ShahinType::Float32 => {
                Some("عائم".to_string())
            }
            ShahinType::Char => Some("حرف".to_string()),
            ShahinType::Byte => Some("بايت".to_string()),
            ShahinType::Struct(name, _) => Some(name.clone()),

            // AO-NESTED-BUILTIN-ENUM-INSTANCE-01: a builtin instance is itself a
            // legal type argument. `بعض(بعض(3))` is `خيار<خيار<عدد>>`; without
            // this recursion the inner instance had no spelling, so the OUTER
            // constructor resolved nothing and the whole program failed closed
            // on a legal nested value (measured: adv03 on both routes).
            ShahinType::Optional(inner) => {
                Some(format!("خيار<{}>", self.concrete_type_spelling(inner)?))
            }
            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                match (base.as_str(), params.len()) {
                    ("خيار" | "اختياري" | "option" | "Optional", 1) => Some(format!(
                        "خيار<{}>",
                        self.concrete_type_spelling(&params[0])?
                    )),
                    ("نتيجه" | "نتيجة" | "result" | "Result", 2) => Some(format!(
                        "نتيجه<{}, {}>",
                        self.concrete_type_spelling(&params[0])?,
                        self.concrete_type_spelling(&params[1])?
                    )),
                    _ => None,
                }
            }

            _ => None,
        }
    }

    /// Builtin instance name (`خيار<عدد>` / `نتيجه<عدد, نص>`) for a type that
    /// IS the aggregate, or `None` when this is not a builtin Option/Result or
    /// a payload type has no concrete spelling.
    fn builtin_enum_instance_name_of(&self, ty: &ShahinType) -> Option<String> {
        match ty {
            ShahinType::Optional(inner) => {
                Some(format!("خيار<{}>", self.concrete_type_spelling(inner)?))
            }
            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                match (base.as_str(), params.len()) {
                    ("خيار" | "اختياري" | "option" | "Optional", 1) => Some(format!(
                        "خيار<{}>",
                        self.concrete_type_spelling(&params[0])?
                    )),
                    ("نتيجه" | "نتيجة" | "result" | "Result", 2) => Some(format!(
                        "نتيجه<{}, {}>",
                        self.concrete_type_spelling(&params[0])?,
                        self.concrete_type_spelling(&params[1])?
                    )),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Canonical tag of a builtin Option/Result variant, or `None` when the
    /// pair is not a builtin family.
    ///
    /// AO-LEGACY-MATCH-BUILTIN-DISCRIMINANT-01: the pattern arms compared the
    /// tag against a discriminant looked up in the user enum registry. Builtin
    /// `خيار`/`نتيجه` are not registered there, so every builtin variant was
    /// discriminant 0 — `بعض` (tag 0) matched by luck while `فشل` (tag 1) never
    /// did, and the error arm of a `طابق` was dead code that fell through to the
    /// arm after it (measured: a failing `نتيجه<عدد, نص>` printed only the
    /// success value and exited 0). Constructors write some/success = 0 and
    /// none/failure = 1 (`lower_builtin_option_ctor`, `lower_builtin_result_ctor`).
    fn builtin_variant_discriminant(enum_name: &str, variant: &str) -> Option<i64> {
        use crate::trait_checker::normalize_arabic_name;
        let base = normalize_arabic_name(enum_name);
        let variant = normalize_arabic_name(variant);
        match base.as_str() {
            "خيار" | "اختياري" | "option" => match variant.as_str() {
                "بعض" | "Some" | "some" => Some(0),
                "لا_شئ" | "لا_شيء" | "None" | "none" => Some(1),
                _ => None,
            },
            "نتيجه" | "نتيجة" | "result" => match variant.as_str() {
                "نجاح" | "Ok" | "ok" => Some(0),
                "فشل" | "Err" | "err" => Some(1),
                _ => None,
            },
            _ => None,
        }
    }

    /// Builtin Option/Result return annotation of a generic function, with
    /// every type argument substituted from the call's own type-param mapping.
    ///
    /// AO-LEGACY-GENERIC-CALL-RETURN-TYPE-01: a generic function declared
    /// `-> خيار<ت>` (or `نتيجه<ت, خ>`) returns a canonical aggregate
    /// (`{ T, i1 }` / `{ { T, E }, i1 }`), never a named struct instance. The
    /// struct-instantiation ladder in `lower_call_expression` can never match
    /// those names, so it left the call destination typed `Number` while the
    /// specialized callee returned the aggregate. The LLVM call then declared
    /// `i64` against a `{ i64, i1 }` definition: the result was truncated, and
    /// the `طابق` that consumed it read a payload as the tag.
    ///
    /// `None` when the annotation is not a builtin family, when a user type
    /// owns the base name (same rule as `resolve_type_identifier`), or when an
    /// argument cannot be resolved to a concrete spellable type — in every one
    /// of those cases the previous behaviour is kept.
    fn specialized_builtin_enum_return(
        &self,
        raw: &str,
        type_param_names: &[String],
        concrete_types: &[ShahinType],
    ) -> Option<ShahinType> {
        let raw = raw.trim();
        let open = raw.find('<')?;
        if !raw.ends_with('>') {
            return None;
        }

        let base_name = raw[..open].trim();
        let base = crate::trait_checker::normalize_arabic_name(base_name);
        let is_optional = matches!(base.as_str(), "خيار" | "اختياري" | "option");
        let is_result = matches!(base.as_str(), "نتيجه" | "نتيجة" | "result");
        if !is_optional && !is_result {
            return None;
        }

        // A user type that owns the name wins; only an UNREGISTERED base is
        // the builtin family.
        if self.lookup_by_name(base_name).is_some()
            || self
                .lookup_by_name(&base_name.replace('\u{0647}', "\u{0629}"))
                .is_some()
        {
            return None;
        }

        // Split the argument list on top-level commas only, so a nested
        // instantiation such as `نتيجه<زوج<عدد, نص>, نص>` keeps its shape.
        let args_src = &raw[open + 1..raw.len() - 1];
        let mut args: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut depth = 0usize;
        for c in args_src.chars() {
            match c {
                '<' => {
                    depth += 1;
                    current.push(c);
                }
                '>' => {
                    depth = depth.saturating_sub(1);
                    current.push(c);
                }
                ',' if depth == 0 => {
                    args.push(current.trim().to_string());
                    current.clear();
                }
                _ => current.push(c),
            }
        }
        if !current.trim().is_empty() {
            args.push(current.trim().to_string());
        }

        let mut resolved: Vec<ShahinType> = Vec::new();
        for arg in &args {
            let ty = match type_param_names.iter().position(|n| n == arg) {
                Some(idx) => concrete_types.get(idx)?.clone(),
                None => {
                    // A concrete argument spelled in the annotation itself.
                    let ident = Identifier {
                        token: Token::Identifier(arg.clone()),
                        value: arg.clone(),
                        span: SourceSpan::default(),
                    };
                    self.resolve_type_identifier(&ident)
                }
            };
            // Only a fully concrete, spellable payload can name an instance.
            self.concrete_type_spelling(&ty)?;
            resolved.push(ty);
        }

        match (is_optional, is_result, resolved.len()) {
            (true, false, 1) => resolved
                .pop()
                .map(|inner| ShahinType::Optional(Box::new(inner))),
            (false, true, 2) => {
                let err = resolved.pop()?;
                let ok = resolved.pop()?;
                Some(ShahinType::Generic("نتيجه".to_string(), vec![ok, err]))
            }
            _ => None,
        }
    }

    /// ShahinType of an operand's own `TypeId`, as recorded by the arena.
    fn operand_shahin_type(&self, op: &Operand) -> Option<ShahinType> {
        match op {
            Operand::Copy(tid, _) | Operand::Move(tid, _) | Operand::Constant(tid, _) => {
                self.type_of(*tid)
            }
        }
    }

    /// Report a builtin Option/Result value whose instance cannot be named.
    /// Fatal: the canonical layout is `{ payload…, i1 tag }` and its width comes
    /// from the instance, so any fallback layout disagrees with the type the
    /// binding was declared with.
    fn emit_unsupported_option_instance(&mut self, shape: &str, why: &str) {
        use crate::diagnostic::{error_codes, DiagnosticBuilder};

        let diagnostic = DiagnosticBuilder::new(
            error_codes::MIR_UNSUPPORTED_OPTION_INSTANCE,
            format!(
                "AO-LEGACY-OPTION-INSTANCE-UNRESOLVED-01: {} — {}؛ الإنزال مُغلق ولم يُولَّد أي أثر",
                shape, why
            ),
        )
        .with_note(
            "التمثيل القانوني للخيار/النتيجة هو { الحمولة…, وسم i1 }، وعرضه وأنواع حقوله تأتي من النسخة نفسها؛ تخمين نسخة يكتب تخطيطاً يخالف نوع المتغير المُعلن.",
        )
        .build();

        self.diagnostics.emit_fatal(diagnostic);
    }

    /// Substitute type parameters in a type with concrete types
    /// We need to know which param position each TypeVar corresponds to
    fn substitute_type_params(
        &self,
        ty: &ShahinType,
        concrete_params: &[ShahinType],
        base_name: &str,
    ) -> ShahinType {
        // Handle TypeVar - this is what the field types actually are
        if let ShahinType::TypeVar(var_id) = ty {
            let normalized = base_name.replace('\u{0647}', "\u{0629}");

            // First check if there's a direct mapping in type_mapping
            if let Some(concrete) = self.type_mapping.get(var_id) {
                return concrete.clone();
            }

            // Find the generic struct definition to get param order
            let found_struct = self.struct_definitions.keys().any(|name| {
                let norm_name = name.replace('\u{0647}', "\u{0629}");
                let base = norm_name.split('<').next().unwrap_or(&norm_name);
                base == normalized || norm_name == normalized
            });
            if found_struct {
                // Use position-based on the TypeVar ID itself (heuristic)
                // This assumes TypeVars are numbered 0, 1, 2... in order
                if *var_id < concrete_params.len() {
                    return concrete_params[*var_id].clone();
                }

                // Fallback
                return ty.clone();
            }

            // If we can't find a mapping, return the TypeVar as-is
            return ty.clone();
        }

        // For non-TypeVar types, clone them
        ty.clone()
    }

    /// Substitute type variables using a name-based mapping (for fuzzy lookup fallback)
    fn substitute_type_vars(
        &self,
        ty: &ShahinType,
        param_map: &HashMap<String, ShahinType>,
        type_param_names: &[String],
        _concrete_types: &[ShahinType],
    ) -> ShahinType {
        match ty {
            ShahinType::TypeVar(id) => {
                // First, try to find by name mapping: this TypeVar ID -> which position in function params
                // The function type params are [TypeParam 0 -> "ا", TypeParam 1 -> "ب"]
                // The struct field might use different TypeVar IDs

                // Try position-based mapping: assume TypeVar IDs are assigned sequentially
                // and correspond to function params in order
                // TypeVar(0) -> type_param_names[0], TypeVar(1) -> type_param_names[1], etc.
                if *id < type_param_names.len() {
                    let param_name = &type_param_names[*id];
                    if let Some(concrete) = param_map.get(param_name) {
                        return concrete.clone();
                    }
                }

                // Also try direct ID lookup in type_mapping (this is the existing mechanism)
                if let Some(concrete) = self.type_mapping.get(id) {
                    return concrete.clone();
                }

                // Fallback
                ty.clone()
            }
            ShahinType::Array(inner, size) => ShahinType::Array(
                Box::new(self.substitute_type_vars(
                    inner,
                    param_map,
                    type_param_names,
                    _concrete_types,
                )),
                size.clone(),
            ),
            ShahinType::Pointer(inner) => ShahinType::Pointer(Box::new(self.substitute_type_vars(
                inner,
                param_map,
                type_param_names,
                _concrete_types,
            ))),
            ShahinType::Ref(inner, mutable) => ShahinType::Ref(
                Box::new(self.substitute_type_vars(
                    inner,
                    param_map,
                    type_param_names,
                    _concrete_types,
                )),
                *mutable,
            ),
            ShahinType::Optional(inner) => ShahinType::Optional(Box::new(
                self.substitute_type_vars(inner, param_map, type_param_names, _concrete_types),
            )),
            ShahinType::Struct(name, fields) => {
                let new_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(n, t)| {
                        (
                            n.clone(),
                            self.substitute_type_vars(
                                t,
                                param_map,
                                type_param_names,
                                _concrete_types,
                            ),
                        )
                    })
                    .collect();
                ShahinType::Struct(name.clone(), new_fields)
            }
            ShahinType::Function(params, ret) => {
                let new_params: Vec<ShahinType> = params
                    .iter()
                    .map(|p| {
                        self.substitute_type_vars(p, param_map, type_param_names, _concrete_types)
                    })
                    .collect();
                let new_ret = Box::new(self.substitute_type_vars(
                    ret,
                    param_map,
                    type_param_names,
                    _concrete_types,
                ));
                ShahinType::Function(new_params, new_ret)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let new_params = params
                    .iter()
                    .map(|p| {
                        self.substitute_type_vars(p, param_map, type_param_names, _concrete_types)
                    })
                    .collect();
                let new_ret = Box::new(self.substitute_type_vars(
                    ret,
                    param_map,
                    type_param_names,
                    _concrete_types,
                ));
                ShahinType::UnsafeFunction(new_params, new_ret)
            }
            _ => ty.clone(),
        }
    }

    /// Specialize a type using the current type mapping
    fn specialize_type(
        &self,
        ty: ShahinType,
        const_args: &std::collections::HashMap<String, ConstExpr>,
    ) -> ShahinType {
        match ty {
            ShahinType::TypeVar(id) => {
                // First try direct ID lookup in type_mapping
                if let Some(conc) = self.type_mapping.get(&id) {
                    return conc.clone();
                }
                // If not found, use the direct mapping from current_generic_params
                // This maps parameter names (like "ب", "ا") directly to concrete types
                // We need to find the right one - use position-based approach
                if id < 1000 {
                    // Small ID - likely a real TypeVar, use position in function's type params
                    // This is a heuristic but works for most cases
                    let params: Vec<_> = self.current_generic_params.values().cloned().collect();
                    if id < params.len() {
                        return params[id].clone();
                    }
                }
                // Fallback
                ty
            }
            ShahinType::Array(inner, size) => {
                let new_size = size.map(|e| substitute_const_expr(&e, const_args));
                ShahinType::Array(Box::new(self.specialize_type(*inner, const_args)), new_size)
            }
            ShahinType::Pointer(inner) => {
                ShahinType::Pointer(Box::new(self.specialize_type(*inner, const_args)))
            }
            ShahinType::Ref(inner, d) => {
                ShahinType::Ref(Box::new(self.specialize_type(*inner, const_args)), d)
            }
            ShahinType::Optional(inner) => {
                ShahinType::Optional(Box::new(self.specialize_type(*inner, const_args)))
            }
            ShahinType::Function(params, ret) => {
                let spec_params = params
                    .into_iter()
                    .map(|p| self.specialize_type(p, const_args))
                    .collect();
                let spec_ret = self.specialize_type(*ret, const_args);
                ShahinType::Function(spec_params, Box::new(spec_ret))
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let spec_params = params
                    .into_iter()
                    .map(|p| self.specialize_type(p, const_args))
                    .collect();
                let spec_ret = self.specialize_type(*ret, const_args);
                ShahinType::UnsafeFunction(spec_params, Box::new(spec_ret))
            }
            ShahinType::Struct(name, fields) => {
                // Check if this is a generic struct that needs field substitution
                if name.contains('<') {
                    // First, try to look up in instantiated_struct_types with the original name
                    // This works when the struct literal uses concrete types like "زوج<عدد, نص>"
                    let normalized = name.replace('\u{0647}', "\u{0629}");
                    if let Some(instantiated) = self.instantiated_struct_types.get(&normalized) {
                        return instantiated.clone();
                    }
                    if let Some(instantiated) = self.instantiated_struct_types.get(&name) {
                        return instantiated.clone();
                    }

                    // If not found (type vars in name like "زوج<ب, ا>"), substitute the fields directly
                    // This handles the case where the return type uses generic params
                    let substituted_fields: Vec<(String, ShahinType)> = fields
                        .iter()
                        .map(|(fname, fty)| {
                            (fname.clone(), self.specialize_type(fty.clone(), const_args))
                        })
                        .collect();

                    // Try to find a matching instantiated type to get the proper name
                    // Look for any struct with the same base name and use its name
                    for (inst_name, inst_ty) in &self.instantiated_struct_types {
                        if let ShahinType::Struct(_, inst_fields) = inst_ty {
                            if inst_fields.len() == substituted_fields.len() {
                                // Check if field types match after substitution
                                let mut all_match = true;
                                for ((_, subst_type), (_, inst_type)) in
                                    substituted_fields.iter().zip(inst_fields.iter())
                                {
                                    // Check if the types match (after substitution)
                                    if !self.types_match(subst_type, inst_type) {
                                        all_match = false;
                                        break;
                                    }
                                }
                                if all_match {
                                    return ShahinType::Struct(
                                        inst_name.clone(),
                                        substituted_fields,
                                    );
                                }
                            }
                        }
                    }

                    // Fallback: just return with substituted fields but original name
                    return ShahinType::Struct(name, substituted_fields);
                }
                // If not a generic struct, return as-is
                ShahinType::Struct(name, fields)
            }
            _ => ty,
        }
    }

    /// Check if two types match (for finding the right instantiated struct)
    fn types_match(&self, a: &ShahinType, b: &ShahinType) -> bool {
        match (a, b) {
            (ShahinType::Number, ShahinType::Number) => true,
            (ShahinType::Str, ShahinType::Str) => true,
            (ShahinType::Float, ShahinType::Float) => true,
            (ShahinType::Boolean, ShahinType::Boolean) => true,
            (ShahinType::Char, ShahinType::Char) => true,
            (ShahinType::Byte, ShahinType::Byte) => true,
            _ => false,
        }
    }

    /// Lower a function definition to MIR
    /// Create an implicit main function from top-level statements
    /// (variable declarations, expression statements, print statements, etc.)
    fn lower_implicit_main(
        &mut self,
        program: &Program,
        statement_indices: &[usize],
    ) -> MirFunction {
        let mut mir = MirFunction::new();
        let ir_name = "shahin_main".to_string();
        mir.name = Some(ir_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            eprintln!(
                "[BUILD] {}:{} name={:?} declared_ret={:?} params={}",
                file!(),
                line!() - 1,
                mir.name,
                None::<String>,
                mir.param_count
            );
        }
        mir.is_entry = true;
        mir.entry_priority = 100; // Low priority - explicit mains take precedence
        mir.param_count = 0;
        mir.returns_struct = false;

        // The implicit main is a compiler-synthesised ABI shim, not an
        // unannotated user function: the entry sequence
        // `define i32 @main() { %result = call i64 @shahin_main() }`
        // is part of the established entry contract. So the i64 return is a
        // declared contract here, and it must be materialised on the
        // MirFunction (M1-ABI-AUTHORITY / A.2) rather than left for codegen
        // to guess.
        self.function_return_types
            .insert(ir_name.clone(), ShahinType::Number);
        mir.return_type = Some(self.intern_type(ShahinType::Number));

        let entry = mir.add_block();
        mir.entry = entry;

        // Reset state for this function
        self.reset_scopes();
        self.next_local_id = 0;
        self.current_function = Some(mir.clone());

        // Lower each top-level statement into the entry block
        let mut current_block = entry;
        for &idx in statement_indices {
            if let Some(stmt) = program.statements.get(idx) {
                current_block = self.lower_statement(stmt.as_ref(), &mut mir, current_block);
            }
        }

        // Add implicit return via a dedicated cleanup block.
        // Using a separate block ensures cleanup instructions (StorageDead/Drop)
        // are the LAST block by ID, so the linear-scan NLL validator sees them last.
        let cleanup_block = mir.add_block();
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Goto(cleanup_block);
        }
        self.drop_all_active_locals(&mut mir, cleanup_block, None);
        if let Some(b) = mir.blocks.get_mut(cleanup_block) {
            b.terminator = Terminator::Return { value: None };
        }

        mir
    }

    fn lower_function(&mut self, func: &FunctionStatement) -> MirFunction {
        let mut mir = MirFunction::new();

        // Set function name - convert Arabic to English for LLVM
        let func_name = func.name.value.clone();

        // Map Arabic function names to English for LLVM compatibility
        use crate::name_sanitizer::NameSanitizer;
        let ir_name = match builtin_runtime_name(&func_name) {
            Some(runtime) => runtime.to_string(),
            None => NameSanitizer::sanitize(&func_name),
        };

        mir.name = Some(ir_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            eprintln!(
                "[BUILD] {}:{} name={:?} declared_ret={:?} params={}",
                file!(),
                line!() - 1,
                mir.name,
                func.return_type.as_ref().map(|t| t.value.clone()),
                mir.param_count
            );
        }

        // Set entry point flags based on function name
        // Priority: 1 (highest) for explicit main, 10 for auto-detected main
        if is_entry_function_name(&func_name) {
            mir.is_entry = true;
            mir.entry_priority = 1; // Highest priority for explicit main
        } else if func_name.contains("الرئيس") && func_name.contains("يه") {
            mir.is_entry = true;
            mir.entry_priority = 10; // Auto-detected Arabic main
        }

        // Store function return type for later use in call expressions
        // Use the IR name (ir_name) as the key, not the Arabic name (func_name)
        //
        // An explicit annotation is authoritative. Otherwise consume the
        // semantic analyzer's resolved signature: value-returning functions
        // infer their result type, while functions with no value return remain
        // canonical Void. Defaulting every omitted annotation to Void erased
        // inferred results and emitted invalid alloca-void call destinations.
        let return_type = func
            .return_type
            .as_ref()
            .map(|ret_id| {
                self.prefer_resolved_return_type(self.resolve_type_identifier(ret_id), &func_name)
            })
            .or_else(|| self.semantic.lookup_function_return_type_legacy(&func_name))
            .unwrap_or(ShahinType::Void);
        let return_type = self.specialize_type(return_type, &std::collections::HashMap::new());
        self.function_return_types
            .insert(ir_name.clone(), return_type.clone());

        // Set returns_struct flag for return-in-registers handling
        mir.returns_struct = matches!(return_type, ShahinType::Struct(_, _));

        // M1-ABI-AUTHORITY / A.2: materialise the same canonical fact on the
        // MirFunction so mir_to_ir never has to guess a return type.
        mir.return_type = Some(self.intern_type(return_type.clone()));

        // Set parameter count
        mir.param_count = func.parameters.len();

        let entry = mir.add_block();
        mir.entry = entry;

        // Reset state for this function
        self.reset_scopes();
        self.next_local_id = 0;
        self.current_function = Some(mir.clone());

        // Add parameters as locals
        for param in &func.parameters {
            let local_id = self.next_local_id;
            self.next_local_id += 1;
            self.define_var(param.name.value.clone(), local_id);

            // Get parameter type
            let param_raw_type = if let Some(ty_id) = &param.param_type {
                self.resolve_type_identifier(ty_id)
            } else {
                ShahinType::Number
            };
            let param_type = self.intern_type(
                self.specialize_type(param_raw_type, &std::collections::HashMap::new()),
            );
            mir.add_local(
                param_type,
                Mutability::Immutable,
                Some(param.name.value.clone()),
            );
        }

        // Add function body to entry block. A declared non-Void return makes the
        // body's trailing expression the function's value, so this block is the
        // tail host and its last expression is lowered through the consuming
        // door (`lower_block_statement` consumes and restores the flag).
        let returns_value = self.declared_returns_value(&mir);
        self.tail_return_host_depth += returns_value as usize;
        let (tail_op, end_block) = self.lower_block_statement(&func.body, &mut mir, entry);
        self.tail_return_host_depth -= returns_value as usize;
        let tail_transfer_failed = self.last_block_tail_transfer_failed;
        // A trailing expression is the function's value when the body falls
        // through (not terminated), the expression itself is not void, and the
        // end block is reachable. The last condition excludes the join block an
        // all-arms-return `if` leaves behind: returning its uninitialised result
        // local from an unreachable block produced wrong MIR after optimization.
        let tail_value =
            if self.last_block_value_is_tail && Self::block_reachable_from_entry(&mir, end_block) {
                Some(tail_op)
            } else {
                None
            };

        // If the last block doesn't have a terminator, add a default return
        let mut needs_implicit_return = false;
        if let Some(b) = mir.blocks.get(end_block) {
            if matches!(b.terminator, Terminator::Unreachable) {
                needs_implicit_return = true;
            }
        }

        if needs_implicit_return {
            let is_void = mir
                .return_type
                .and_then(|tid| self.type_of(tid))
                .is_some_and(|ty| matches!(ty, ShahinType::Void));
            // Implicit tail-expression return: `{ 5 }`, a tail `اذا`/`طابق`.
            // The block already dropped its scope-exit locals and kept the
            // trailing expression's temporary, so returning the operand is the
            // block-as-value model the `if`/`طابق` arms already use.
            if let Some(tail) = tail_value {
                if is_void {
                    self.drop_all_active_locals(&mut mir, end_block, None);
                } else {
                    self.drop_all_active_locals(&mut mir, end_block, Some(&tail));
                }
                let value = if is_void { None } else { Some(tail) };
                if let Some(b) = mir.blocks.get_mut(end_block) {
                    b.terminator = Terminator::Return { value };
                }
                return mir;
            }
            // The end block is `Unreachable` whenever the body did not end in a
            // terminator — but an `if` whose arms all return still leaves a join
            // block behind. Only a block control can actually reach is a missing
            // return; the value emitted below then exists solely so `--force`
            // can continue past the diagnostic with a defined result.
            if !is_void
                && !tail_transfer_failed
                && Self::block_reachable_from_entry(&mir, end_block)
            {
                self.emit_missing_return(format!(
                    "الدالة '{}' تعلن نوع الإرجاع {:?} لكن جسمها لا يرجّع قيمة في كل المسارات",
                    func.name.value,
                    mir.return_type.and_then(|tid| self.type_of(tid))
                ));
            }
            // Drop all active locals before implicit return, using a dedicated
            // cleanup block so it is the last block by ID.
            let cleanup_block = mir.add_block();
            if let Some(b) = mir.blocks.get_mut(end_block) {
                b.terminator = Terminator::Goto(cleanup_block);
            }
            self.drop_all_active_locals(&mut mir, cleanup_block, None);
            if let Some(b) = mir.blocks.get_mut(cleanup_block) {
                b.terminator = Terminator::Return { value: None };
            }
        }

        // CONTRACT-133 (#133): hand the collected deref-store facts to the gate.
        // Lowering produced them; it does not rule on them.
        mir.deref_store_facts = std::mem::take(&mut self.deref_store_facts);

        mir
    }

    /// Lower a block statement to MIR
    /// Whether execution can fall through from `block` to a successor — i.e. the
    /// block was NOT hard-terminated by `return`/`throw`/`break`/`continue`.
    ///
    /// Used to decide where a block's scope cleanup (`Drop` + `StorageDead`)
    /// belongs: a hard-terminated block owns the cleanup (its continuation is
    /// unreachable), whereas a block that merely *continued* into a successor
    /// (e.g. the continuation of a call terminator) must let the cleanup follow
    /// it — a block's locals stay live until the very end of the block,
    /// including across inner calls.
    /// D2-C3 (AO-OWNERSHIP-DROP-SCHEDULE-D1): emit, into `block`, the `Drop`s for
    /// the owned locals of the loop-body scope (and of every block nested inside it)
    /// before a `اكسر` / `أكمل` jump.
    ///
    /// Scope: every `scope_locals` level from the innermost active loop's body base
    /// (pushed by the loop lowering) up to the current block. Only locals that are
    /// still declared in an ACTIVE scope are considered, so a local whose scope was
    /// already closed is never re-destroyed. Locals already moved-from are skipped
    /// (the schedule already transferred them, and the codegen nulls a moved slot).
    /// Destruction order is reverse declaration order (LIFO), matching the
    /// block-exit sweep.
    fn emit_jump_scope_drops(&mut self, mir: &mut MirFunction, block: BlockId) {
        let Some(&base) = self.loop_scope_base.last() else {
            return;
        };
        if base >= self.scope_locals.len() {
            return;
        }
        let mut locals: Vec<LocalId> = Vec::new();
        for scope in self.scope_locals.iter().skip(base) {
            for &local_id in scope {
                if !locals.contains(&local_id) {
                    locals.push(local_id);
                }
            }
        }
        for local_id in locals.into_iter().rev() {
            if self.moved_locals.contains(&local_id) || !self.needs_drop(local_id, mir) {
                continue;
            }
            if let Some(b) = mir.blocks.get_mut(block) {
                b.push_instruction(Instruction::Drop(
                    Place::local_only(local_id),
                    crate::mir::DROP_ID_UNASSIGNED,
                ));
            }
        }
    }

    fn block_falls_through(mir: &MirFunction, block: BlockId) -> bool {
        matches!(
            mir.blocks.get(block).map(|b| &b.terminator),
            Some(Terminator::Goto(_))
                | Some(Terminator::Call { .. })
                | Some(Terminator::SwitchInt { .. })
                | Some(Terminator::DropAndContinue(..))
                | Some(Terminator::Yield { .. })
                | Some(Terminator::InlineAsm { .. })
                | Some(Terminator::CoroutineDrop { .. })
        )
    }

    fn lower_block_statement(
        &mut self,
        block: &BlockStatement,
        mir: &mut MirFunction,
        mut current_block: BlockId,
    ) -> (Operand, BlockId) {
        // enter a new scope
        self.enter_scope();

        // Is this block the body of a value-returning function/method, or an arm
        // of a branch whose value a transfer consumes? The host flag is consumed
        // here only: a block nested inside the body (a closure body, a loop body)
        // is not a value position, so the tail door must not fire for it — while
        // an `اذا` / `طابق` arm *is*: its trailing place leaves the arm's scope
        // and lands in the branch's result.
        let is_return_body = self.tail_return_host_depth > 0;
        let is_value_host = is_return_body || self.branch_value_host_depth > 0;
        let saved_tail_depth = std::mem::replace(&mut self.tail_return_host_depth, 0);

        let mut last_op = Operand::Constant(self.semantic.number_type(), Constant::Int(0));
        // A trailing expression only yields a value if it is not a void
        // expression (e.g. a call to a void function/builtin). Function and
        // method lowering consume `last_block_value_is_tail` to decide whether
        // the operand can be returned.
        let mut last_expr_is_value = false;

        // Track the next_local_id before entering the block so we can find
        // which locals were declared inside it, and emit StorageDead on exit.
        let locals_before = self.next_local_id;
        let mut locals_before_last: Option<usize> = None;
        let mut latest_active_block = current_block;

        for (i, stmt) in block.statements.iter().enumerate() {
            let is_last = i == block.statements.len() - 1;

            if is_last {
                if let Some(expr_stmt) = stmt.as_any().downcast_ref::<ExpressionStatement>() {
                    if let Some(expr) = &expr_stmt.expression {
                        locals_before_last = Some(self.next_local_id);
                        let block_before = current_block;
                        // A body's trailing expression is the function's value, so
                        // it is lowered through the SAME consuming door as
                        // `ارجع <expr>`: the authority's `Return` fact flips a
                        // non-`Copy` place to `Move` and marks it moved, which is
                        // what keeps this block's scope-exit sweep from destroying
                        // the value the caller is about to receive.
                        // `terminal` says the transferred value lands in the block's
                        // *terminator* (a return), which is how the gate re-anchors a
                        // carrier record against the emitted move. An arm's value
                        // lands in an ordinary `Assign` of the branch result, so only
                        // a return body is terminal here.
                        let (op, b) = if is_value_host {
                            self.lower_consuming_expression(
                                expr.as_ref(),
                                mir,
                                current_block,
                                is_return_body,
                            )
                        } else {
                            self.lower_expression(expr.as_ref(), mir, current_block)
                        };
                        last_op = op;
                        last_expr_is_value = self.expression_yields_value(expr.as_ref(), mir);
                        current_block = b;
                        if current_block != block_before {
                            latest_active_block = if Self::block_falls_through(mir, block_before) {
                                current_block
                            } else {
                                block_before
                            };
                        }
                        continue;
                    }
                }
            }

            let block_before = current_block;
            current_block = self.lower_statement(stmt.as_ref(), mir, current_block);
            // If the statement terminated the block (return/throw/break/continue),
            // the returned block is an unreachable continuation: use the
            // terminated block for scope cleanup.  Otherwise the statement merely
            // continued into a successor block (e.g. a call continuation) and the
            // cleanup must follow it — otherwise this block's locals are ended
            // before the continuation still reads them (an NLL false positive).
            if current_block != block_before {
                latest_active_block = if Self::block_falls_through(mir, block_before) {
                    current_block
                } else {
                    block_before
                };
            }
        }

        // Emit Drop and StorageDead for every local declared inside this block,
        // EXCEPT locals created by the last expression (they may be needed by the caller).
        // If the last statement terminated the block (return/throw), the scope-exit drops
        // are already handled by drop_all_active_locals — only emit StorageDead.
        let block_was_terminated = current_block != latest_active_block;
        let locals_after = self.next_local_id;
        let initialized_at_scope_exit =
            definitely_initialized_locals_at_block_end(mir, latest_active_block);
        if locals_after > locals_before {
            let locals_needing_drop: Vec<usize> = (locals_before..locals_after)
                .rev()
                                        .filter(|&local_id| {
                            initialized_at_scope_exit.contains(&local_id)
                                && self.needs_drop(local_id, mir)
                                && !self.moved_locals.contains(&local_id)
                        })
                .collect();

            // Borrowed targets whose reference is still read by the block's
            // terminator must NOT be StorageDead'd in this block (the end-of-
            // block cleanup would otherwise end the target's storage before the
            // terminator reads the reference — an NLL false positive). Their
            // storage end belongs to the caller/next block.
            //
            // The ref-local → target binding is read straight off the emitted
            // MIR borrows (`Assign(ref, Borrow(_, _, target))`), so it covers
            // every borrow form (declaration initialiser, call argument,
            // assignment), not only `var x = &y`.
            let mut borrow_target_of: Vec<Option<usize>> = vec![None; self.next_local_id];
            for blk in &mir.blocks {
                for ins in &blk.instructions {
                    if let Instruction::Assign(dest, Rvalue::Borrow(_, _, place)) = ins {
                        let d = dest.local();
                        if d < borrow_target_of.len() {
                            borrow_target_of[d] = Some(place.local());
                        }
                    }
                }
            }
            let mut term_borrowed_targets: Vec<usize> = Vec::new();
            if latest_active_block < mir.blocks.len() {
                let reads = {
                    let term = &mir.blocks[latest_active_block].terminator;
                    crate::detector_nll::terminator_read_locals(term)
                };
                for r in &reads {
                    if let Some(Some(t)) = borrow_target_of.get(*r) {
                        term_borrowed_targets.push(*t);
                    }
                }
            }

            if let Some(b) = mir.blocks.get_mut(latest_active_block) {
                // D2-C2: the DROP half of the sweep skips locals that a NESTED
                // block's own scope-exit sweep already destroyed (`scope_dropped`).
                // Re-destroying them here is what put an unguarded `Drop` into a
                // loop's exit block -- reachable with zero iterations, i.e. with the
                // slot never written.
                //
                // The exclusion is deliberately keyed on "already destroyed", not on
                // "declared directly here": compiler temporaries belong to no scope,
                // so a declaration-based filter silently pushed them down into
                // `drop_all_active_locals` (which lands in the function cleanup
                // block) and re-created the very defect.
                for local_id in (locals_before..locals_after).rev() {
                    if let Some(before_last) = locals_before_last {
                        if local_id >= before_last {
                            continue;
                        }
                    }
                    if term_borrowed_targets.contains(&local_id) {
                        continue;
                    }
                    if !block_was_terminated
                        && locals_needing_drop.contains(&local_id)
                        && !self.scope_dropped.contains(&local_id)
                    {
                        b.push_instruction(Instruction::Drop(
                            Place::local_only(local_id),
                            crate::mir::DROP_ID_UNASSIGNED,
                        ));
                        self.scope_dropped.insert(local_id);
                    }
                    // StorageDead ends once per block: a later function-level
                    // sweep must not append a duplicate for the same local.
                    let already_dead_here = b.instructions.iter().any(|instruction| {
                        matches!(instruction, Instruction::StorageDead(dead) if *dead == local_id)
                    });
                    if !already_dead_here {
                        b.push_instruction(Instruction::StorageDead(local_id));
                    }
                }
            }
        }

        // exit the scope
        self.exit_scope();

        // A body's tail value must not name something this block destroys.
        //
        // The consuming door above flips a fact-carrying place to `Move` and marks
        // the local moved, which is what keeps the scope-exit sweep from emitting
        // its `Drop`. A tail that still names a local the sweep destroyed has no
        // canonical transfer behind it — measured before this guard: a tail-returned
        // array was freed by `shahin_array_free` in the callee, the caller read the
        // dangling handle back (length `0`), and the Gate reported `Accept` with two
        // drop sites, i.e. a double release hidden behind a `Copy`. Fail closed:
        // the value is not returned and the program is rejected with a specific
        // diagnostic instead of compiling the hazard.
        let tail_transfer_failed = if is_return_body && last_expr_is_value && !block_was_terminated
        {
            match &last_op {
                Operand::Copy(_, p) | Operand::Move(_, p) => {
                    let local_id = p.local();
                    local_id >= locals_before
                        && locals_before_last.map_or(false, |before_last| local_id < before_last)
                        && !self.moved_locals.contains(&local_id)
                        && initialized_at_scope_exit.contains(&local_id)
                        && self.needs_drop(local_id, mir)
                }
                _ => false,
            }
        } else {
            false
        };
        if tail_transfer_failed {
            self.emit_tail_return_not_transferred();
        }
        self.last_block_tail_transfer_failed = tail_transfer_failed;
        self.tail_return_host_depth = saved_tail_depth;

        // D2-C1: propagate the hard-termination signal to the caller. When the block
        // was terminated, `current_block` is the jump target and must NOT be written
        // into as if it were a fallthrough continuation.
        self.last_block_terminated = block_was_terminated;
        self.last_block_value_is_tail =
            last_expr_is_value && !block_was_terminated && !tail_transfer_failed;

        (last_op, current_block)
    }

    /// Lower a statement to MIR, returning the active block after statement execution
    fn lower_statement(
        &mut self,
        stmt: &dyn Statement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let any = stmt.as_any();

        // D2-C1: every arm below either falls through (leaving the flag `false`) or
        // hard-terminates (setting it `true`). The flag is the ONLY way a caller can
        // tell the two apart, because both cases return a `BlockId`.
        self.last_block_terminated = false;

        // Try to downcast to each statement type
        if let Some(var) = any.downcast_ref::<VarStatement>() {
            self.lower_variable(var, mir, block)
        } else if let Some(const_stmt) = any.downcast_ref::<ConstStatement>() {
            // #176: `ثابت` is a binding. The legacy lowering had no arm for it,
            // so even after the semantic side learns the name the value would
            // never reach MIR. Lower it through the same path as `متغير`
            // (mutability enforcement is a separate open defect on both routes).
            let as_var = VarStatement {
                token: const_stmt.token.clone(),
                name: const_stmt.name.clone(),
                var_type: const_stmt.const_type.clone(),
                value: const_stmt.value.clone(),
                span: const_stmt.span.clone(),
            };
            self.lower_variable(&as_var, mir, block)
        } else if let Some(print_stmt) = any.downcast_ref::<PrintStatement>() {
            self.lower_print_statement(print_stmt, mir, block)
        } else if let Some(expr_stmt) = any.downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &expr_stmt.expression {
                // Lower the expression to an operand; use the returned block
                let (_, b) = self.lower_expression(expr.as_ref(), mir, block);
                b
            } else {
                block
            }
        } else if let Some(ret) = any.downcast_ref::<ReturnStatement>() {
            let b = self.lower_return(ret, mir, block);
            self.last_block_terminated = true;
            b
        } else if let Some(block_stmt) = any.downcast_ref::<BlockStatement>() {
            let (_, b) = self.lower_block_statement(block_stmt, mir, block);
            b
        } else if let Some(unsafe_stmt) = any.downcast_ref::<UnsafeBlockStatement>() {
            // The unsafe boundary is a semantic-only construct: legacy
            // `SemanticAnalyzer::analyze_unsafe_block` already enforced the
            // depth rules before lowering. Dropping the body here would erase
            // every FFI call and raw dereference at codegen time (the body owns
            // its own scope, mirroring `analyze_block_statement`).
            let (_, b) = self.lower_block_statement(&unsafe_stmt.body, mir, block);
            b
        } else if let Some(for_stmt) = any.downcast_ref::<ForStatement>() {
            self.lower_for_statement(for_stmt, mir, block)
        } else if let Some(cfor_stmt) = any.downcast_ref::<CForStatement>() {
            self.lower_c_for_statement(cfor_stmt, mir, block)
        } else if let Some(_break_stmt) = any.downcast_ref::<BreakStatement>() {
            if let Some(&(break_target, _)) = self.loop_target_stack.last() {
                // D2-C3: leaving the body scope destroys its owned locals AT the jump.
                self.emit_jump_scope_drops(mir, block);
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.terminator = Terminator::Break {
                        target: break_target,
                    };
                }
                // Return the break target (no further statements in this block)
                self.last_block_terminated = true;
                break_target
            } else {
                self.emit_diagnostic("break outside loop".to_string());
                block
            }
        } else if let Some(_continue_stmt) = any.downcast_ref::<ContinueStatement>() {
            if let Some(&(_, continue_target)) = self.loop_target_stack.last() {
                // D2-C3: `continue` leaves the body scope as well.
                self.emit_jump_scope_drops(mir, block);
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.terminator = Terminator::Continue {
                        target: continue_target,
                    };
                }
                self.last_block_terminated = true;
                continue_target
            } else {
                self.emit_diagnostic("continue outside loop".to_string());
                block
            }
        } else if let Some(switch_stmt) = any.downcast_ref::<SwitchStatement>() {
            self.lower_switch_statement(switch_stmt, mir, block).1
        } else {
            // Other statement types - skip for now
            block
        }
    }

    /// Lower a variable read consumed by a transfer host (binding, assignment,
    /// struct-field value, return value, or a by-value call argument).
    ///
    /// AO-OWNERSHIP-SECURITY (Path B): the flip to `Operand::Move` is gated on
    /// the canonical move carrier — it fires ONLY when the materializer recorded
    /// a `MoveFact` for this exact source expression (`move_fact_for_span`),
    /// mirroring `ArenaToMir`'s fact-gated flip. No fact = no canonical transfer
    /// evidence here, so the read stays `Copy`. Call arguments receive canonical
    /// facts according to builtin ownership signatures or the by-value Shahin
    /// function contract; extern arguments remain borrowed. Every flip is
    /// recorded in `mir.move_records` anchored to the fact so the Gate can verify
    /// it.
    /// A value reaches a user binding through an anonymous compiler temporary:
    /// the initializer (a field read, a call result, ...) writes the owning
    /// handle into the temp, then the binding receives a shallow `Copy` of it.
    /// The temporary is dead after that store, so its scope-exit drop must be
    /// suppressed — otherwise it frees the allocation the binding now owns
    /// (use-after-free, and a double free on the next loop iteration).
    ///
    /// The operand deliberately stays a `Copy`: flipping it to `Move` would
    /// need a canonical transfer record, and a fact-less `Move` is a false Move
    /// at the Gate (UAM). The transfer is instead modelled inside the release
    /// axis, which re-arms the copied token as live (see
    /// `ReleaseState::transfer_place`).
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
        // Named locals are user bindings: copying one value into another keeps
        // the source's ownership, it does not transfer it.
        if mir.locals[src_local].name.is_some() {
            return;
        }
        let source_owns = self
            .type_of(mir.locals[src_local].ty)
            .is_some_and(|ty| self.type_needs_drop(&ty));
        if !source_owns {
            return;
        }
        self.moved_locals.insert(src_local);
        self.definitely_moved_locals.insert(src_local);
    }

    /// #32 (A) — AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01 (legacy carrier).
    ///
    /// `متغير س = م[0].اسم` reads the field through an indexed element into a
    /// fresh owned temporary; the binding is that temporary's single consumer,
    /// so the canonical `Bind` fact is a transfer of the TEMP — the container
    /// is not consumed (the read deep-copies the leaf; #28). `projected_move_place`
    /// can only serve an identifier-rooted projection, so this shape used to
    /// fall through to a `Copy` and the authority's guaranteed move had no
    /// carrier (false-Copy at the gate). Rejecting the fact instead is not a
    /// repair: it left the temp and the binding sharing one allocation, which
    /// the rejected design measured as a double free on Arena and a silent
    /// miscompile on Legacy. Moving the temp is the sound carrier: codegen
    /// nulls its handle and the drop sweep sees it uninitialized, leaving one
    /// owner.
    ///
    /// Scoped to the binding host, a DIRECT indexed object, and an anonymous
    /// temp created by this initializer. Every other shape keeps its previous
    /// fail-closed path.
    fn indexed_field_read_binding_operand(
        &mut self,
        value: &dyn Expression,
        operand: &Operand,
        mir: &mut MirFunction,
        block: BlockId,
        first_temp_local: LocalId,
        dest_local: LocalId,
    ) -> Option<Operand> {
        let field = value.as_any().downcast_ref::<FieldAccess>()?;
        // The object must be a PLACE PATH (29-C §1 Site 2): a directly indexed
        // object (the #32 shape) or a nested field path whose own read this
        // binder consumes (`ن.موقع.مدينة`, `م[0].موقع.مدينة`). `nested_place_path`
        // is the ONLY widening; every guard below is unchanged, so a source
        // outliveable by its container keeps whatever edge it had.
        if !Self::nested_place_path(field.object.as_ref()) {
            return None;
        }
        let fact = self.semantic.move_fact_for_span(&field.span)?;
        let Operand::Copy(ty, place) = operand else {
            return None;
        };
        let temp = place.local();
        let anonymous = place.projection().is_empty()
            && temp >= first_temp_local
            && temp != dest_local
            && temp < mir.locals.len()
            && mir.locals[temp].name.is_none()
            && self
                .type_of(*ty)
                .is_some_and(|shahin_ty| self.type_needs_drop(&shahin_ty));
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
        let statement = mir
            .blocks
            .get(block)
            .map(|b| b.instructions.len())
            .unwrap_or(0);
        mir.add_move_record(MirMoveRecord {
            place: place.clone(),
            ty: *ty,
            location: Location { block, statement },
            terminal: false,
            fact: Some(fact),
        });
        self.moved_locals.insert(temp);
        self.definitely_moved_locals.insert(temp);
        Some(Operand::Move(*ty, place))
    }

    /// 29-C — is `object` a FIELD PATH rooted in a real place rather than in a
    /// struct literal built at this read?
    ///
    /// The #32 carrier moves the read's own anonymous result temp; that is a
    /// different allocation from the one the object still owns, so the soundness
    /// question is only whether the object itself is the declaring container's
    /// slot. A literal (`شخص { .. }.اسم`) or a call result is the read's own
    /// single-use owner, and it is NOT this carrier's shape: it keeps the
    /// previous path. An indexed root (`م[0]`) is the #32 shape verbatim.
    /// Anything else (a parenthesised or otherwise composite expression that is
    /// not itself a field path) also keeps it.
    ///
    /// A nested field OBJECT is accepted because its operand is that read's own
    /// result temp (`ن.داخلي` materialises `د` in an anonymous temp before the
    /// leaf `حقل` is read), which this carrier moves exactly as #32 moves an
    /// indexed leaf's temp. The container keeps its independent copy (#28).
    fn nested_place_path(object: &dyn Expression) -> bool {
        object.as_any().downcast_ref::<IndexExpression>().is_some()
            || object.as_any().downcast_ref::<FieldAccess>().is_some()
    }

    /// A consume-plus-mint allocator (`shahin_realloc(ptr, n)`,
    /// `shahin_str_merge(a, b)`) frees the allocation its first argument names
    /// and returns a fresh one. The backend passes a local handle by pointer
    /// (only a literal argument is `shahin_strdup`-ed) and the callee frees it,
    /// so the caller-side drop must be retired here or the scope sweep frees the
    /// same allocation a second time.
    ///
    /// The operand stays a `Copy`: a fact-less `Move` at a builtin call is a
    /// false Move at the Gate (UAM). Consumption is modelled in the release
    /// axis, where these symbols are the `DBLFREE_CONSUMING_ALLOC_SYMBOLS` set.
    /// A later re-binding of the same local removes it from `moved_locals`, so
    /// the value it then owns is still destroyed at scope exit.
    fn mark_consumed_allocator_args(&mut self, callee: &str, args: &[Operand]) {
        if !crate::ownership_gate::DBLFREE_CONSUMING_ALLOC_SYMBOLS.contains(&callee) {
            return;
        }
        let Some(Operand::Copy(ty, place) | Operand::Move(ty, place)) = args.first() else {
            return;
        };
        if !place.is_simple() {
            return;
        }
        let is_string = self
            .type_of(*ty)
            .is_some_and(|ty| matches!(ty, ShahinType::Str));
        // B17 (#68, D41-D43): `مصفوفة_حرر` is a public release that CONSUMES the
        // container. The operand stays a `Copy` (the backend passes the local's
        // own pointer), and the consumption is retired here so the scope sweep
        // cannot free the same allocation a second time.
        let is_array_release = crate::ownership_gate::ARRAY_RELEASE_SYMBOLS.contains(&callee)
            && self
                .type_of(*ty)
                .is_some_and(|ty| matches!(ty, ShahinType::Array(_, _)));
        if !is_string && !is_array_release {
            return;
        }
        self.moved_locals.insert(place.local());
        self.definitely_moved_locals.insert(place.local());
    }

    /// Lower an expression whose value a canonical transfer consumes.
    ///
    /// The subtree counter is what lets a nested `اذا` / `طابق` arm recognise that
    /// its trailing place escapes the arm's scope (`lower_block_statement`), so
    /// the arm's own transfer goes through this same door instead of being
    /// destroyed by the arm's scope-exit sweep.
    fn lower_consuming_expression(
        &mut self,
        expr: &dyn crate::ast::Expression,
        mir: &mut MirFunction,
        block: BlockId,
        terminal: bool,
    ) -> (Operand, BlockId) {
        self.branch_value_host_depth += 1;
        let out = self.lower_consuming_expression_inner(expr, mir, block, terminal);
        self.branch_value_host_depth -= 1;
        out
    }

    fn lower_consuming_expression_inner(
        &mut self,
        expr: &dyn crate::ast::Expression,
        mir: &mut MirFunction,
        block: BlockId,
        terminal: bool,
    ) -> (Operand, BlockId) {
        // F-PMF3 (owner-authorised): a consuming non-Copy *projected* place
        // (`obj.field`) is a partial move of the projection, exactly like a
        // whole-place identifier move. Route it through the same
        // canonical-provenance gate, keyed by the `FieldAccess` span, BEFORE the
        // generic read path (`lower_field_access`) materialises a dead
        // `Rvalue::FieldAccess` temporary. Three independently written
        // components already assume this shape: the Path B authority records a
        // non-Copy `MoveFact` for the projected place, the drop schedule expands
        // the struct drop field-by-field and skips moved fields, and the Gate's
        // UAM contract treats a projected move as a real move. Fail-closed: no
        // fact, or an unresolvable base place, falls through to the existing
        // read path.
        if let Some(fa) = expr.as_any().downcast_ref::<FieldAccess>() {
            if let Some(fact) = self.semantic.move_fact_for_span(&fa.span) {
                if let Some((place, field_ty, base_local)) = self.projected_move_place(fa, mir) {
                    // The base local is only *partially* moved, so it must NOT
                    // enter `moved_locals` (which suppresses whole-local drops):
                    // the remaining fields still need dropping. The moved field
                    // is excluded from the struct drop by the schedule's
                    // partial-move machinery (MoveData -> `mark_field_moved` ->
                    // `Open` expansion).
                    self.moved_locals.remove(&base_local);
                    self.definitely_moved_locals.remove(&base_local);
                    let statement = mir
                        .blocks
                        .get(block)
                        .map(|b| b.instructions.len())
                        .unwrap_or(0);
                    mir.add_move_record(MirMoveRecord {
                        place: place.clone(),
                        ty: field_ty,
                        location: Location { block, statement },
                        terminal,
                        fact: Some(fact),
                    });
                    return (Operand::Move(field_ty, place), block);
                }
            }
        }

        let (operand, next_block) = self.lower_expression(expr, mir, block);

        if let Operand::Move(_, place) = &operand {
            self.moved_locals.insert(place.local());
            self.definitely_moved_locals.insert(place.local());
        }

        // A fresh aggregate literal is a temporary whose owned payload has no
        // other owner. When the authority recorded a transfer fact for this
        // host (Assign/StructField/Return), install it as a `Move` so the
        // consumer owns the value and the temporary is not destroyed a second
        // time at scope exit. Arrays carry a runtime handle; struct literals
        // carry owned fields (strings/arrays) created for this one host.
        let literal_span = expr
            .as_any()
            .downcast_ref::<ArrayLiteral>()
            .map(|al| al.span)
            .or_else(|| {
                expr.as_any()
                    .downcast_ref::<StructLiteral>()
                    .map(|sl| sl.span)
            });
        if let Some(literal_span) = literal_span {
            if let Operand::Copy(ty, place) = &operand {
                if let Some(fact) = self.semantic.move_fact_for_span(&literal_span) {
                    let ty = *ty;
                    let place = place.clone();
                    self.moved_locals.insert(place.local());
                    self.definitely_moved_locals.insert(place.local());
                    let statement = mir
                        .blocks
                        .get(next_block)
                        .map(|b| b.instructions.len())
                        .unwrap_or(0);
                    mir.add_move_record(MirMoveRecord {
                        place: place.clone(),
                        ty,
                        location: Location {
                            block: next_block,
                            statement,
                        },
                        terminal,
                        fact: Some(fact),
                    });
                    return (Operand::Move(ty, place), next_block);
                }
            }
        }

        if let Some(ident) = expr.as_any().downcast_ref::<crate::ast::Identifier>() {
            if let Operand::Copy(_, place) = &operand {
                // Canonical provenance gate: flip to Move ONLY when a fact
                // exists for this exact source expression. Also skip if this
                // local was already moved here (e.g. reused as a prior
                // argument) to avoid a double-move.
                if let Some(fact) = self.semantic.move_fact_for_span(&ident.span) {
                    // Emit the canonical Move (and its carrier record) for EVERY
                    // fact-carrying consuming use — even when this local was
                    // already moved on some other control-flow path. The
                    // `moved_locals` set is path-insensitive, so suppressing the
                    // flip here downgrades a move on a mutually-exclusive path
                    // (e.g. a move in an `if` plus a move on the fall-through, or
                    // a move in each arm of an `if/else`) into a `Copy`, which
                    // the gate then reports as a false-Copy → false Reject on a
                    // legal program. Whether a use-after-move is real is decided
                    // path-sensitively (by NLL and the gate), not here.
                    // (`moved_locals` is unchanged — the local was already a
                    // member — so drop scheduling is unaffected.)
                    self.moved_locals.insert(place.local());
                    self.definitely_moved_locals.insert(place.local());
                    let ty = if place.local() < mir.locals.len() {
                        mir.locals[place.local()].ty
                    } else {
                        self.semantic.number_type()
                    };
                    let statement = mir
                        .blocks
                        .get(next_block)
                        .map(|b| b.instructions.len())
                        .unwrap_or(0);
                    mir.add_move_record(MirMoveRecord {
                        place: place.clone(),
                        ty,
                        location: Location {
                            block: next_block,
                            statement,
                        },
                        terminal,
                        fact: Some(fact),
                    });
                    return (Operand::Move(ty, place.clone()), next_block);
                }
            }
        }

        // A call result is a fresh temporary rather than a named place, but
        // when it is the value of a struct field its canonical StructField
        // fact authorizes transferring that temporary into the aggregate.
        // Keep this separate from the identifier path above so ordinary call
        // arguments and non-field expression contexts cannot manufacture a
        // move.
        if let Some(call) = expr.as_any().downcast_ref::<CallExpression>() {
            let is_array_constructor = call
                .function
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
                .map(|id| {
                    matches!(
                        crate::trait_checker::normalize_arabic_name(&id.value).as_str(),
                        "مصفوفة_جديدة" | "مصفوفه_جديده"
                    )
                })
                .unwrap_or(false);
            if let (Operand::Copy(ty, place), Some(fact)) =
                (&operand, self.semantic.move_fact_for_span(&call.span))
            {
                if !is_array_constructor {
                    return (operand, next_block);
                }
                let ty = *ty;
                let place = place.clone();
                let statement = mir
                    .blocks
                    .get(next_block)
                    .map(|b| b.instructions.len())
                    .unwrap_or(0);
                mir.add_move_record(MirMoveRecord {
                    place: place.clone(),
                    ty,
                    location: Location {
                        block: next_block,
                        statement,
                    },
                    terminal,
                    fact: Some(fact),
                });
                self.moved_locals.insert(place.local());
                self.definitely_moved_locals.insert(place.local());
                return (Operand::Move(ty, place), next_block);
            }
        }

        (operand, next_block)
    }

    /// F-PMF3: resolve a consuming `obj.field` transfer to its projected base
    /// place when the object is a plain local identifier and the field resolves
    /// in the struct definition. Returns `(projected place, field type, base
    /// local)`. Any other object shape (nested access, dereference, call, enum
    /// variant, ...) returns `None` so the caller falls back to the existing
    /// read path: such shapes are not served by the authority's single-field
    /// projection transfer, so materialising a projection move for them would
    /// fabricate evidence (fail-closed).
    fn projected_move_place(
        &mut self,
        fa: &FieldAccess,
        mir: &MirFunction,
    ) -> Option<(Place, TypeId, LocalId)> {
        let object_ident = fa.object.as_any().downcast_ref::<Identifier>()?;
        let base_local = self.lookup_var(&object_ident.value)?;
        let struct_name = self.get_struct_name(fa.object.as_ref(), mir)?;
        // Struct type names are registered under one Arabic form while the AST
        // carries the lexer-normalized form, so try both (mirrors the field
        // store path).
        let type_id = self
            .lookup_by_name(&struct_name)
            .or_else(|| self.lookup_by_name(&struct_name.replace('\u{0647}', "\u{0629}")))?;
        let fields = self.struct_fields(type_id)?;
        let field_name = &fa.field.value;
        let field_idx = fields
            .iter()
            .position(|(n, _)| n == field_name)
            .or_else(|| {
                fields
                    .iter()
                    .position(|(n, _)| n == &field_name.replace('\u{0647}', "\u{0629}"))
            })?;
        let field_ty = self.intern_type(fields[field_idx].1.clone());
        let place = Place::Local {
            local: base_local,
            projection: vec![Projection::Field(field_idx as FieldId)],
        };
        Some((place, field_ty, base_local))
    }

    /// D-8 M2: the two element shapes a borrow can be rooted at — the array
    /// local itself, or a struct field that holds an array. Returns the base
    /// place and the ARRAY type; anything else (a nested element, an indexed
    /// field path, a reference-to-array parameter) has no servable place and
    /// stays on the `E40009` barrier.
    fn element_borrow_base(
        &mut self,
        expr: &dyn Expression,
        mir: &MirFunction,
    ) -> Option<(Place, TypeId)> {
        let any = expr.as_any();
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let local = self.lookup_var(&ident.value)?;
            let ty = mir.locals.get(local)?.ty;
            if !matches!(self.type_of(ty)?, ShahinType::Array(_, _)) {
                return None;
            }
            return Some((Place::local_only(local), ty));
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            let object = field.object.as_any().downcast_ref::<Identifier>()?;
            let local = self.lookup_var(&object.value)?;
            let base_ty = mir.locals.get(local)?.ty;
            let (field_idx, field_ty) =
                self.struct_field_of_operand_type(base_ty, &field.field.value)?;
            if !matches!(self.type_of(field_ty)?, ShahinType::Array(_, _)) {
                return None;
            }
            return Some((
                Place::Local {
                    local,
                    projection: vec![Projection::Field(field_idx)],
                },
                field_ty,
            ));
        }
        None
    }

    /// Element types the runtime keeps INLINE: the slot holds the value
    /// itself, so its address is a referent. Boxed elements (aggregates,
    /// optionals, nested arrays) have no address of their own and are not
    /// borrowable yet.
    fn element_borrow_supported(ty: &ShahinType) -> bool {
        matches!(
            ty,
            ShahinType::Str
                | ShahinType::Number
                | ShahinType::Int64
                | ShahinType::Char
                | ShahinType::Float
                | ShahinType::Float64
                | ShahinType::Float32
        )
    }

    /// D-8 M2: lower `&م[i]` / `&س.عناصر[i]` into a real MIR place ending in
    /// `Projection::Index`. The index is materialised into its own local
    /// because the projection names a local, not an operand.
    ///
    /// Returns the reference local; the caller decides whether it becomes a
    /// binding or an expression operand.
    fn lower_element_borrow(
        &mut self,
        inner: &dyn Expression,
        mutable: bool,
        span: &crate::source_manager::SourceSpan,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(BlockId, LocalId)> {
        let index_expr = inner.as_any().downcast_ref::<IndexExpression>()?;

        let (base_place, base_ty) = self.element_borrow_base(index_expr.left.as_ref(), mir)?;
        let element_ty = self.array_element_type_of(base_ty)?;
        if !Self::element_borrow_supported(&self.type_of(element_ty)?) {
            return None;
        }
        let element = self.type_of(element_ty)?;

        let (index_op, block) = self.lower_expression(index_expr.index.as_ref(), mir, block);
        let index_local = match index_op {
            Operand::Copy(_, place) if place.is_simple() => place.local(),
            other => {
                let local = self.next_local_id;
                self.next_local_id += 1;
                mir.add_local(self.semantic.number_type(), Mutability::Immutable, None);
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.push_instruction(Instruction::StorageLive(local));
                    b.push_instruction(Instruction::Assign(
                        Place::local_only(local),
                        Rvalue::Use(self.semantic.number_type(), other),
                    ));
                }
                local
            }
        };

        let ref_type = self.intern_type(ShahinType::Ref(Box::new(element), mutable));
        let ref_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(ref_type, Mutability::Immutable, None);
        let ref_place = Place::local_only(ref_local);

        let mut borrow_place = base_place;
        match &mut borrow_place {
            Place::Local { projection, .. } => projection.push(Projection::Index(index_local)),
        }

        let kind = if mutable {
            BorrowKind::Mutable
        } else {
            BorrowKind::Shared
        };
        let instruction = Instruction::Assign(
            ref_place,
            Rvalue::Borrow(ref_type, kind, borrow_place.clone()),
        );

        if let Some(b) = mir.blocks.get_mut(block) {
            let stmt_idx = b.instructions.len();
            b.push_instruction(instruction);
            self.register_borrow(mir, kind, borrow_place.clone(), block, stmt_idx, Some(span));

            if ref_local >= mir.borrow_source.len() {
                mir.borrow_source.resize(ref_local + 1, None);
            }
            mir.borrow_source[ref_local] = Some(borrow_place.local());
        }

        Some((block, ref_local))
    }

    /// Lower a variable declaration to MIR
    fn lower_variable(
        &mut self,
        var: &VarStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let local_id = self.next_local_id;
        self.next_local_id += 1;

        // An explicit annotation is the declaration's type: the initializer is
        // checked against it during semantic analysis, so lowering must not let
        // inference replace it. This is what carries a raw `مؤشر` through to
        // MIR (an unannotated FFI result would otherwise be guessed as عدد).
        // An unresolvable annotation falls back to inference rather than
        // fabricating a concrete type.
        let annotation_type = var
            .var_type
            .as_ref()
            .map(|annotation| self.resolve_type_identifier(annotation))
            .filter(|ty| !matches!(ty, ShahinType::Unknown));
        let var_type = match annotation_type {
            Some(ty) => self.intern_type(ty),
            None => {
                if let Some(ref value) = var.value {
                    self.infer_type_from_expression(value.as_ref(), mir)
                } else {
                    self.semantic.number_type()
                }
            }
        };

        let mutability = Mutability::Immutable;

        mir.add_local(var_type, mutability, Some(var.name.value.clone()));
        self.define_var(var.name.value.clone(), local_id);

        // Emit StorageLive when the variable is declared
        // This is needed for NLL (Non-Lexical Lifetimes) analysis
        if let Some(b) = mir.blocks.get_mut(block) {
            b.push_instruction(Instruction::StorageLive(local_id));
        }

        let mut current_block = block;

        // If there's an initializer, generate the assignment
        if let Some(value) = &var.value {
            let first_temp_local = self.next_local_id;
            // For struct literals, pass the target place to avoid creating a temporary
            let target_place = Place::local_only(local_id);

            // Special handling for reference expressions: &x, &mut x, &s.x, &mut s.x
            if let Some(ref_expr) = value.as_any().downcast_ref::<ReferenceExpression>() {
                let inner_expr = &ref_expr.expression;
                let inner_any = inner_expr.as_any();
                let borrow_kind = if ref_expr.is_mutable {
                    BorrowKind::Mutable
                } else {
                    BorrowKind::Shared
                };

                // Handle &identifier
                if let Some(inner_ident) = inner_any.downcast_ref::<Identifier>() {
                    if let Some(src_local_id) = self.lookup_var(&inner_ident.value) {
                        let ref_local_id = self.next_local_id;
                        self.next_local_id += 1;

                        let src_type_id = mir.locals[src_local_id].ty;
                        let src_shahin_ty =
                            self.type_of(src_type_id).unwrap_or(ShahinType::Unknown);

                        let ref_type = self.intern_type(ShahinType::Ref(
                            Box::new(src_shahin_ty),
                            ref_expr.is_mutable,
                        ));
                        mir.add_local(ref_type, Mutability::Immutable, None);
                        let ref_place = Place::local_only(ref_local_id);

                        let src_place = Place::local_only(src_local_id);
                        let rvalue = Rvalue::Borrow(ref_type, borrow_kind, src_place);
                        let instruction = Instruction::Assign(ref_place.clone(), rvalue);

                        // The source place is needed by the borrow record below;
                        // it must be built before the rvalue consumes it.
                        if let Some(b) = mir.blocks.get_mut(current_block) {
                            let stmt_idx = b.instructions.len();
                            b.push_instruction(instruction);
                            self.register_borrow(
                                mir,
                                borrow_kind,
                                Place::local_only(src_local_id),
                                current_block,
                                stmt_idx,
                                Some(&ref_expr.span),
                            );

                            if ref_local_id >= mir.borrow_source.len() {
                                mir.borrow_source.resize(ref_local_id + 1, None);
                            }
                            mir.borrow_source[ref_local_id] = Some(src_local_id);
                        }

                        let var_name = var.name.value.clone();
                        self.redefine_var(var_name, ref_local_id);

                        return current_block;
                    }
                }

                // Handle &s.x and &mut s.x — borrow a struct field (split-borrow support)
                if let Some(field_access) = inner_any.downcast_ref::<FieldAccess>() {
                    if let Some(inner_ident) =
                        field_access.object.as_any().downcast_ref::<Identifier>()
                    {
                        if let Some(src_local_id) = self.lookup_var(&inner_ident.value) {
                            let struct_name = self
                                .get_struct_name(field_access.object.as_ref(), mir)
                                .unwrap_or_default();
                            let field_name = &field_access.field.value;

                            if let Some(type_id) = self.lookup_by_name(&struct_name) {
                                if let Some(fields) = self.struct_fields(type_id) {
                                    if let Some(field_idx) =
                                        fields.iter().position(|(n, _)| n == field_name)
                                    {
                                        let field_ty = fields[field_idx].1.clone();
                                        let ref_type = self.intern_type(ShahinType::Ref(
                                            Box::new(field_ty),
                                            ref_expr.is_mutable,
                                        ));

                                        let ref_local_id = self.next_local_id;
                                        self.next_local_id += 1;
                                        mir.add_local(ref_type, Mutability::Immutable, None);
                                        let ref_place = Place::local_only(ref_local_id);

                                        let borrow_place = Place::Local {
                                            local: src_local_id,
                                            projection: vec![Projection::Field(
                                                field_idx as FieldId,
                                            )],
                                        };

                                        let rvalue = Rvalue::Borrow(
                                            ref_type,
                                            borrow_kind,
                                            borrow_place.clone(),
                                        );
                                        let instruction =
                                            Instruction::Assign(ref_place.clone(), rvalue);

                                        if let Some(b) = mir.blocks.get_mut(current_block) {
                                            let stmt_idx = b.instructions.len();
                                            b.push_instruction(instruction);
                                            self.register_borrow(
                                                mir,
                                                borrow_kind,
                                                borrow_place,
                                                current_block,
                                                stmt_idx,
                                                Some(&ref_expr.span),
                                            );

                                            if ref_local_id >= mir.borrow_source.len() {
                                                mir.borrow_source.resize(ref_local_id + 1, None);
                                            }
                                            mir.borrow_source[ref_local_id] = Some(src_local_id);
                                        }

                                        let var_name = var.name.value.clone();
                                        self.redefine_var(var_name, ref_local_id);
                                        return current_block;
                                    }
                                }
                            }
                        }
                    }
                }

                // D-8 M2: `&م[i]` / `&س.عناصر[i]` — the element IS a place the
                // carrier can name, so the binding takes the reference local
                // like `&x` and `&s.f` do.
                if let Some((next, ref_local)) = self.lower_element_borrow(
                    inner_expr.as_ref(),
                    ref_expr.is_mutable,
                    &ref_expr.span,
                    mir,
                    current_block,
                ) {
                    let var_name = var.name.value.clone();
                    self.redefine_var(var_name, ref_local);
                    return next;
                }

                // D-8: every other borrow target (`&*مؤشر`, a nested field
                // path) has no place this carrier can name. The variable
                // was previously left uninitialised here, which compiled and
                // then read the slot through a null pointer.
                self.emit_unsupported_borrow_place(inner_expr.as_ref(), ref_expr.is_mutable);
            } else {
                // D3-A (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 4): a DIRECT call's
                // return value is a fresh compiler temporary whose only consumer is
                // this binding, so the binding is a genuine ownership TRANSFER. The
                // previous shape created a temporary for the call destination and then
                // bound the variable with a `Copy`, leaving TWO locals naming one
                // owning pointer of which only the variable was destroyed: the gate
                // reported `OGA-DROP-MISSING-DROP` for the temporary and rejected the
                // (legal) program.
                //
                // Making the binding a `Move` does not work either: the canonical
                // materializer records `MoveFact`s for source *reads*, and a call
                // result has no source expression to anchor one, so an unbacked move
                // is (correctly) reported as an evidence gap (`OGA-UAM-UNRESOLVED`).
                //
                // The fix is therefore structural: hand the variable's own place to
                // the call lowering as the destination hint, so the call writes its
                // result straight into the variable's slot. No temporary, no transfer,
                // nothing to drop twice -- `س` is the single owner from the start.
                // `AO-LEGACY-OPTION-CTOR-IFLET-01`: a builtin `بعض(…)` /
                // `لا_شيء` initializer is a fresh aggregate exactly like a call
                // result. Handing it the binding's slot keeps one owner from the
                // start (the aggregate is built *in* `س`, not copied into it),
                // which is what the call hint already guarantees for calls.
                if value.as_any().downcast_ref::<CallExpression>().is_some()
                    || value.as_any().downcast_ref::<SomeExpression>().is_some()
                    || value.as_any().downcast_ref::<NoneExpression>().is_some()
                {
                    self.call_dest_hint = Some(Place::local_only(local_id));
                }
                let (mut operand, new_block) = if let Some(sl) =
                    value.as_any().downcast_ref::<StructLiteral>()
                {
                    // Pass the target place for struct literals
                    self.lower_struct_literal(sl, mir, current_block, Some(target_place.clone()))
                } else if let Some(al) = value.as_any().downcast_ref::<ArrayLiteral>() {
                    // F6: build the literal in the binding's own slot (single owner).
                    self.lower_array_literal(al, mir, current_block, Some(target_place.clone()))
                } else if let Some(ix) = value.as_any().downcast_ref::<IndexExpression>() {
                    // An indexed read hands back a value the compiler produced
                    // (`shahin_array_get` yields a fresh duplicate), so the
                    // binding's slot IS the call destination: no intermediate
                    // owner is created and the drop sweep schedules exactly one
                    // destruction, on the binding.
                    self.lower_index_expression(ix, mir, current_block, Some(target_place.clone()))
                } else {
                    self.lower_consuming_expression(value.as_ref(), mir, current_block, false)
                };
                self.call_dest_hint = None;
                current_block = new_block;

                // #32 (A): an indexed field read materialises its result in a
                // fresh owned temporary, and this binding is that temporary's
                // single consumer. Serve the canonical Bind fact by moving the
                // TEMPORARY (the read already deep-copied the leaf; the
                // container is not consumed), instead of failing to project the
                // move out of the container. See the helper.
                if let Some(moved) = self.indexed_field_read_binding_operand(
                    value.as_ref(),
                    &operand,
                    mir,
                    current_block,
                    first_temp_local,
                    local_id,
                ) {
                    operand = moved;
                }

                // D3-A: when the initialiser wrote the variable's own slot (the call
                // consumed the destination hint), or it is a struct literal that already
                // wrote its target place, the binding has happened -- no self-assignment
                // is emitted and there is no second owner to account for.
                let bound_in_place = matches!(
                    &operand,
                    Operand::Copy(_, place)
                        if place.is_simple() && place.local() == local_id
                );
                if bound_in_place || value.as_any().downcast_ref::<StructLiteral>().is_some() {
                    let var_name = var.name.value.clone();
                    self.define_var(var_name, local_id);
                    return current_block;
                }

                // Check if this is a closure assignment - if so, register the mapping
                if let Some(closure) = value.as_any().downcast_ref::<ClosureLiteral>() {
                    // Get the actual closure name that was generated
                    // Since the closure was already lowered, we can get it from the closure_functions
                    if let Some(ClosureLiteral { span: _, .. }) =
                        value.as_any().downcast_ref::<ClosureLiteral>()
                    {
                        // Get the last closure function that was added
                        if let Some(last_closure) = self.closure_functions.last() {
                            if let Some(name) = &last_closure.name {
                                // Store captured variable names and modes alongside the function name
                                let cap_info: Vec<(String, CaptureMode)> = closure
                                    .captures
                                    .borrow()
                                    .iter()
                                    .map(|c| (c.name.clone(), c.mode.clone()))
                                    .collect();
                                self.closure_var_map
                                    .insert(var.name.value.clone(), (name.clone(), cap_info));
                            }
                        }
                    }
                }

                // The binding now takes a shallow `Copy` of the initializer's
                // handle. When that handle sits in an unnamed owning temporary
                // (field read, aggregate read), the temporary is dead after the
                // store: retire its scope-exit drop so it cannot free the
                // allocation the binding owns. `bound_in_place` returns early
                // above because then the binding IS the only owner.
                self.consume_anonymous_owned_temp(&operand, local_id, first_temp_local, mir);

                // Add assignment instruction (only if not struct literal, which already wrote to target)
                if value.as_any().downcast_ref::<StructLiteral>().is_none() {
                    let place = Place::local_only(local_id);
                    let rvalue = Rvalue::Use(var_type, operand);
                    let instruction = Instruction::Assign(place, rvalue);

                    if let Some(b) = mir.blocks.get_mut(current_block) {
                        b.push_instruction(instruction);
                    }
                }
            }
        }

        current_block
    }

    /// Lower a print statement to MIR
    fn lower_print_statement(
        &mut self,
        print_stmt: &PrintStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let mut current_block = block;

        // Lower the expression to print
        let (arg_op, new_block) =
            self.lower_expression(print_stmt.expression.as_ref(), mir, current_block);
        current_block = new_block;

        // Primitive values retain the generic print sentinel. A concrete
        // aggregate instead calls its exact printable-trait implementation.
        let mut print_func = Operand::Constant(self.semantic.number_type(), Constant::Int(-1));
        let argument_type_id = match &arg_op {
            Operand::Copy(type_id, place) | Operand::Move(type_id, place) => {
                if place.is_simple() {
                    mir.locals
                        .get(place.local())
                        .map(|local| local.ty)
                        .or(Some(*type_id))
                } else {
                    Some(*type_id)
                }
            }
            Operand::Constant(type_id, _) => Some(*type_id),
        };
        if let Some(ShahinType::Struct(type_name, _)) =
            argument_type_id.and_then(|type_id| self.type_of(type_id))
        {
            let normalized_type_name = crate::trait_checker::normalize_arabic_name(&type_name);
            let printable_trait_name = crate::trait_checker::normalize_arabic_name("قابل_للطباعة");
            if let Some((params, _)) = self
                .semantic
                .lookup_trait_impl_legacy(&printable_trait_name, &normalized_type_name)
                .and_then(|methods| methods.get("اطبع").cloned())
            {
                if params.len() == 1 {
                    let source_type_name = type_name.replace('\u{0647}', "\u{0629}");
                    let raw_name = format!("{}#اطبع", source_type_name);
                    let function_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_name);
                    print_func = Operand::Constant(
                        self.semantic.number_type(),
                        Constant::String(function_name),
                    );
                }
            }
        }

        let map_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Call {
                func: print_func,
                args: vec![arg_op],
                destination: None,
                target: map_block,
                unwind: map_block,
                return_type: None,
            };
        }

        map_block
    }

    /// Infer type from expression
    fn infer_type_from_expression(&mut self, expr: &dyn Expression, mir: &MirFunction) -> TypeId {
        let any = expr.as_any();

        if any.downcast_ref::<IntegerLiteral>().is_some() {
            return self.semantic.number_type();
        }
        if any.downcast_ref::<StringLiteral>().is_some() {
            return self.semantic.string_type();
        }
        if any.downcast_ref::<BooleanLiteral>().is_some() {
            return self.semantic.boolean_type();
        }
        if any.downcast_ref::<FloatLiteral>().is_some() {
            return self.semantic.float_type();
        }

        // F6-a (`AO-CORPUS-TRIAGE-01`): an ARRAY LITERAL's type is the array of its
        // (first) element's type. Without this arm the function fell through to the
        // final `number_type()` fallback, so `متغير م = [1, 2, 3]` declared `م` as a
        // NUMBER while `lower_array_literal` interned `Array(Number, None)` -- two
        // identities for one value. That mismatch is what forced the literal into a
        // second local, which left two owners of one runtime handle and made the
        // process die with STATUS_HEAP_CORRUPTION at teardown.
        if let Some(array_expr) = any.downcast_ref::<ArrayLiteral>() {
            let elem_type_id = match array_expr.elements.first() {
                Some(first) => self.infer_type_from_expression(first.as_ref(), mir),
                None => self.semantic.number_type(),
            };
            if let Some(elem) = self.type_of(elem_type_id) {
                return self.intern_type(ShahinType::Array(Box::new(elem), None));
            }
        }

        // Handle identifiers - look up their type in MIR locals
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            if let Some(local_id) = self.lookup_var(&ident.value) {
                if local_id < mir.locals.len() {
                    return mir.locals[local_id].ty;
                }
            }
        }

        // Handle reference expressions: &x or &mut x
        if let Some(ref_expr) = any.downcast_ref::<ReferenceExpression>() {
            let inner_type_id = self.infer_type_from_expression(ref_expr.expression.as_ref(), mir);
            if let Some(inner_type) = self.type_of(inner_type_id) {
                return self.intern_type(ShahinType::Ref(
                    Box::new(inner_type.clone()),
                    ref_expr.is_mutable,
                ));
            }
        }

        // Handle field access - return the field type if we can determine the struct
        if let Some(field_access) = any.downcast_ref::<FieldAccess>() {
            if let Some(struct_name) = self.get_struct_name(field_access.object.as_ref(), mir) {
                // Normalize struct name for lookup
                let normalized_name = struct_name.replace('\u{0647}', "\u{0629}");
                if let Some(type_id) = self.lookup_by_name(&normalized_name) {
                    if let Some(ShahinType::Struct(_, fields)) = self.type_of(type_id) {
                        for (fname, fty) in fields {
                            if fname == field_access.field.value {
                                return self.intern_type(fty.clone());
                            }
                        }
                    }
                }
            }

            // #32 (B) — AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01: a field read
            // whose object is an INDEXED place (`م[0].اسم`) has no struct name
            // through `get_struct_name`, which walks only identifiers and field
            // paths. This arm used to fall through to the numeric default, so
            // `متغير س = م[0].اسم` declared `س` as `عدد` while the read itself
            // materialized a `نص` result temp — the binding slot and the read
            // disagreed, and `اطبع(س)` took the integer path on a heap pointer.
            // The element type of an indexed object is already known to this
            // inference (the `IndexExpression` arm below returns the array's
            // element type), so resolve the field from it and keep the slot and
            // the read in agreement.
            // 29-C — extend the same resolution to a NESTED field path
            // (`م[0].موقع.مدينة`): the object is then a `FieldAccess` whose own
            // inferred type is the middle struct, resolved by this same inference
            // recursively. Scoped to PLACE-PATH objects (`IndexExpression` or
            // `FieldAccess`) whose inferred type is a struct; any other unresolved
            // shape keeps the previous numeric default rather than inferring a
            // struct the expression does not have. This is type inference only —
            // the move carrier and the Gate are untouched, so the shape stays
            // fail-closed at lowering exactly as before (no acceptance is claimed
            // or produced by this change).
            let object_is_place_path = field_access
                .object
                .as_any()
                .downcast_ref::<IndexExpression>()
                .is_some()
                || field_access
                    .object
                    .as_any()
                    .downcast_ref::<FieldAccess>()
                    .is_some();
            if object_is_place_path {
                let element_tid =
                    self.infer_type_from_expression(field_access.object.as_ref(), mir);
                let element_ty = self.type_of(element_tid).unwrap_or(ShahinType::Unknown);
                let element_ty = match element_ty {
                    ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => *inner,
                    other => other,
                };
                if let ShahinType::Struct(_, fields) = element_ty {
                    let field_name = field_access.field.value.replace('\u{0647}', "\u{0629}");
                    for (fname, fty) in &fields {
                        let candidate = fname.replace('\u{0647}', "\u{0629}");
                        if candidate == field_name {
                            return self.intern_type(fty.clone());
                        }
                    }
                }
            }
        }

        // Handle struct literal - return the struct type
        if let Some(struct_expr) = any.downcast_ref::<StructLiteral>() {
            let struct_type_name = struct_expr.struct_type.value.clone();
            // Normalize the struct name for lookup and storage
            let normalized_name = struct_type_name.replace('\u{0647}', "\u{0629}");

            // First, try to look up the instantiated type from semantic analysis
            // This has the correctly substituted field types!
            if let Some(instantiated_type) = self.instantiated_struct_types.get(&normalized_name) {
                return self.intern_type(instantiated_type.clone());
            }
            // Also try without normalization
            if let Some(instantiated_type) = self.instantiated_struct_types.get(&struct_type_name) {
                return self.intern_type(instantiated_type.clone());
            }

            // Look up the struct type from type context by name
            if let Some(type_id) = self.lookup_by_name(&normalized_name) {
                return type_id;
            }

            // If not found, still try to get fields from instantiated_struct_types
            // This handles generic types like "زوج<ب, ا>"
            if normalized_name.contains('<') {
                // Parse the type params from the generic name (e.g., "ب", "ا" from "زوج<ب, ا>")
                let start_idx = normalized_name.find('<').unwrap_or(0);
                let end_idx = normalized_name.rfind('>').unwrap_or(normalized_name.len());
                let params_str = &normalized_name[start_idx + 1..end_idx];
                let param_names: Vec<String> = params_str
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect();

                // Try to find a matching instantiated type by comparing resolved param types
                for (name, ty) in &self.instantiated_struct_types {
                    if let ShahinType::Struct(_, fields) = ty {
                        if !fields.is_empty() && fields.len() == param_names.len() {
                            // Resolve each param name to its concrete type using current_generic_params
                            let mut resolved_params: Vec<ShahinType> = Vec::new();
                            for pn in &param_names {
                                if let Some(ct) = self.current_generic_params.get(pn) {
                                    resolved_params.push(ct.clone());
                                } else {
                                    resolved_params.clear();
                                    break;
                                }
                            }

                            // Check if resolved params match the field types
                            if resolved_params.len() == fields.len() {
                                let mut all_match = true;
                                for ((_, field_type), resolved) in
                                    fields.iter().zip(resolved_params.iter())
                                {
                                    if !self.types_match(field_type, resolved) {
                                        all_match = false;
                                        break;
                                    }
                                }
                                if all_match {
                                    // Use the fields from this instantiated type!
                                    return self.intern_type(ShahinType::Struct(
                                        name.clone(),
                                        fields.clone(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }

            // Last resort: create with empty fields
            return self.intern_type(ShahinType::Struct(
                normalized_name,
                Vec::new(), // Fields will be filled in from struct definition
            ));
        }

        // Handle enum variant access - return the enum type
        if let Some(enum_variant) = any.downcast_ref::<EnumVariantAccess>() {
            let enum_name = &enum_variant.enum_type.value;
            // Look up the enum type from type context
            if let Some(type_id) = self.lookup_by_name(enum_name) {
                return type_id;
            }
        }

        // Handle call expressions - use the function's return type from our map
        if let Some(call) = any.downcast_ref::<CallExpression>() {
            // Get the function name
            if let Some(ident) = call.function.as_any().downcast_ref::<Identifier>() {
                use crate::name_sanitizer::NameSanitizer;
                let original_name = &ident.value;
                let sanitized_name = NameSanitizer::sanitize(original_name);

                // Check if this is a generic function
                let is_generic = self.generic_functions.contains_key(original_name)
                    || self.generic_functions.contains_key(&sanitized_name);

                if is_generic {
                    // For generic functions, we need to infer the return type based on arguments
                    // Collect concrete types from arguments
                    let mut concrete_types: Vec<ShahinType> = Vec::new();
                    for arg_expr in &call.arguments {
                        let arg_type_id = self.infer_type_from_expression(arg_expr.as_ref(), mir);
                        if let Some(shahin_type) = self.type_of(arg_type_id) {
                            concrete_types.push(shahin_type.clone());
                        }
                    }

                    // For generic functions, use fuzzy lookup directly (like lower_call_expression does)
                    if let Some(gen_func) = self
                        .generic_functions
                        .get(original_name)
                        .or_else(|| self.generic_functions.get(&sanitized_name))
                    {
                        if let Some(ref ret_id) = gen_func.return_type {
                            // Get the raw return type name from AST
                            let raw_ret_type_name = ret_id.value.clone();

                            // Get type parameter names from function definition
                            let type_param_names: Vec<String> = gen_func
                                .type_params
                                .iter()
                                .map(|tp| tp.name.value.clone())
                                .collect();

                            // Build mapping from type param names to concrete types
                            let mut param_to_concrete: std::collections::HashMap<
                                String,
                                ShahinType,
                            > = std::collections::HashMap::new();
                            for (i, param_name) in type_param_names.iter().enumerate() {
                                if i < concrete_types.len() {
                                    param_to_concrete
                                        .insert(param_name.clone(), concrete_types[i].clone());
                                }
                            }

                            // Extract base struct name and do fuzzy lookup
                            let base_struct_name = raw_ret_type_name
                                .split('<')
                                .next()
                                .unwrap_or(&raw_ret_type_name)
                                .trim()
                                .to_string();

                            // Try fuzzy lookup in instantiated_struct_types
                            for (key, ty) in &self.instantiated_struct_types {
                                if key.starts_with(&base_struct_name) {
                                    if let ShahinType::Struct(_, ref inst_fields) = ty {
                                        // Substitute type vars in fields
                                        let mut substituted_fields: Vec<(String, ShahinType)> =
                                            Vec::new();
                                        let mut all_concrete = true;
                                        for (fname, ftype) in inst_fields {
                                            let substituted = self.substitute_type_vars(
                                                ftype,
                                                &param_to_concrete,
                                                &type_param_names,
                                                &concrete_types,
                                            );
                                            if matches!(substituted, ShahinType::TypeVar(_)) {
                                                all_concrete = false;
                                            }
                                            substituted_fields.push((fname.clone(), substituted));
                                        }

                                        if all_concrete {
                                            let result =
                                                ShahinType::Struct(key.clone(), substituted_fields);
                                            return self.intern_type(result);
                                        }
                                    }
                                }
                            }

                            // Fallback: create struct directly using field substitution
                            // Get the struct definition to find field order
                            if let Some(gen_func) = self
                                .generic_functions
                                .get(original_name)
                                .or_else(|| self.generic_functions.get(&sanitized_name))
                            {
                                if let Some(ref ret_id) = gen_func.return_type {
                                    let ret_type_name = ret_id.value.clone();
                                    if ret_type_name.contains('<') {
                                        // Parse type args from return type: "زوج<ب, ا>"
                                        let args_start = ret_type_name.find('<').expect("[ICE-026] INV-M3 violated: '<' not found in generic return type") + 1;
                                        let args_end = ret_type_name.rfind('>').expect("[ICE-026] INV-M3 violated: '>' not found in generic return type");
                                        let type_arg_order: Vec<&str> = ret_type_name
                                            [args_start..args_end]
                                            .split(',')
                                            .map(|s| s.trim())
                                            .collect();

                                        // Map each type arg to the corresponding concrete type by position
                                        let mut ordered_concrete: Vec<ShahinType> = Vec::new();
                                        for type_arg in &type_arg_order {
                                            for (param_idx, param_name) in
                                                type_param_names.iter().enumerate()
                                            {
                                                if *param_name == *type_arg {
                                                    if param_idx < concrete_types.len() {
                                                        ordered_concrete.push(
                                                            concrete_types[param_idx].clone(),
                                                        );
                                                    }
                                                    break;
                                                }
                                            }
                                        }

                                        // Get struct fields from definition and substitute
                                        let def_key = base_struct_name.clone();
                                        if let Some(type_id) = self.lookup_by_name(&def_key) {
                                            if let Some(ShahinType::Struct(_, def_fields)) =
                                                self.type_of(type_id)
                                            {
                                                let mut final_fields: Vec<(String, ShahinType)> =
                                                    Vec::new();
                                                for (i, (fname, _)) in def_fields.iter().enumerate()
                                                {
                                                    if i < ordered_concrete.len() {
                                                        final_fields.push((
                                                            fname.clone(),
                                                            ordered_concrete[i].clone(),
                                                        ));
                                                    }
                                                }
                                                let result = ShahinType::Struct(
                                                    base_struct_name.clone(),
                                                    final_fields,
                                                );
                                                return self.intern_type(result);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Non-generic function - use the simple lookup
                let func_name = crate::ast_to_mir::get_c_runtime_name(original_name);

                // Look up the return type from our map
                if let Some(return_type) = self.function_return_types.get(&func_name) {
                    return self.intern_type(return_type.clone());
                }

                // Builtins are never AST declarations, so the map above misses
                // them. Consult the canonical registry: an i64 slot for a Str
                // result made the drop sweep free the temp while the variable
                // still held a copy — returning that variable returned freed
                // memory. Raw pointers (`حجز`) are non-owning (spec
                // 04_ownership.md §3.6) and must keep their pointer type.
                return match crate::builtin_registry::builtin_return_type_name(original_name) {
                    "number" | "void" => self.semantic.number_type(),
                    "float" => self.semantic.float_type(),
                    "string" => self.semantic.string_type(),
                    "boolean" => self.semantic.boolean_type(),
                    "char" => self.intern_type(ShahinType::Char),
                    "array<number>" => {
                        self.intern_type(ShahinType::Array(Box::new(ShahinType::Number), None))
                    }
                    "array<string>" => {
                        self.intern_type(ShahinType::Array(Box::new(ShahinType::Str), None))
                    }
                    "pointer" => {
                        self.intern_type(ShahinType::Pointer(Box::new(ShahinType::Byte)))
                    }
                    _ => self.semantic.number_type(),
                };
            }
        }

        // Handle array literals
        if let Some(arr) = any.downcast_ref::<ArrayLiteral>() {
            let elem_type_id = if let Some(first) = arr.elements.first() {
                self.infer_type_from_expression(first.as_ref(), mir)
            } else {
                self.semantic.number_type()
            };
            let elem_type = self.type_of(elem_type_id).unwrap_or(ShahinType::Number);
            return self.intern_type(ShahinType::Array(Box::new(elem_type), None));
        }

        // An indexed read has the ARRAY's element type: `م[0]` on `مصفوفة<نص>`
        // is `نص`, not a number. Without this arm an unannotated
        // `متغير ش = أ[0]` defaulted to عدد while `lower_index_expression`
        // typed the call result with the element type -- two identities for
        // one value, so the store was ill-typed and the binding's drop/print
        // overload were judged as integer. The rule mirrors the lowering
        // exactly so the declared slot and the call destination agree.
        if let Some(index_expr) = any.downcast_ref::<IndexExpression>() {
            let left_tid = self.infer_type_from_expression(index_expr.left.as_ref(), mir);
            let left_shahin = self.type_of(left_tid).unwrap_or(ShahinType::Unknown);
            if let ShahinType::Array(inner, _) = left_shahin {
                return self.intern_type(*inner);
            }
            return left_tid;
        }

        // A cast's type is its target. Without this arm an unannotated
        // `متغير ع = س كـ_غير_آمن مؤشر` fell through to the numeric default,
        // so the slot was i64 while the operand was i8* and passing it to an
        // extern (e.g. `ذاكرة_انسخ`) produced an ill-typed call.
        if let Some(cast) = any.downcast_ref::<CastExpression>() {
            let target = self.resolve_type_identifier(&cast.target_type);
            if !matches!(target, ShahinType::Unknown) {
                return self.intern_type(target);
            }
            return self.infer_type_from_expression(cast.expression.as_ref(), mir);
        }

        // A method call's type is its canonical return type, resolved through
        // the same tables lowering uses. Without this arm an unannotated
        // `متغير p = نقطة.جديد(...)` was declared as a NUMBER even though the
        // call destination held the struct; every later `p.method()` then lost
        // the receiver's type and lowering emitted a call to an `Unknown#...`
        // target.
        if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            let receiver_tid = self.infer_type_from_expression(method_call.object.as_ref(), mir);
            let receiver_ty = self.type_of(receiver_tid).unwrap_or(ShahinType::Unknown);
            let inner = match &receiver_ty {
                ShahinType::Ref(inner, _) => inner.as_ref(),
                _ => &receiver_ty,
            };
            let (base_name, type_args) = match inner {
                ShahinType::Generic(name, params) => (Some(name.clone()), params.clone()),
                _ => (
                    self.get_struct_name(method_call.object.as_ref(), mir),
                    Vec::new(),
                ),
            };
            if let Some(base) = base_name {
                if let Some(ret) =
                    self.lookup_method_return_type(&base, &method_call.method.value, &type_args)
                {
                    return self
                        .intern_type(self.specialize_type(ret, &std::collections::HashMap::new()));
                }
            }
            // Unresolved: `lower_method_call` emits the diagnostic and uses
            // the same continuation value, so the slot and the call agree.
            return self.semantic.number_type();
        }

        // `بعض(ق)` types as `خيار<نوع ق>`; a bare `لا_شيء` has no payload of its
        // own, so the declared type is the only source of its instance (an
        // unannotated `لا_شيء` keeps `Optional<Unknown>` and lowering then fails
        // closed instead of guessing a layout).
        if let Some(some_expr) = any.downcast_ref::<SomeExpression>() {
            let inner_tid = self.infer_type_from_expression(some_expr.value.as_ref(), mir);
            if let Some(inner) = self.type_of(inner_tid) {
                return self.intern_type(ShahinType::Optional(Box::new(inner)));
            }
        }
        if any.downcast_ref::<NoneExpression>().is_some() {
            return self.intern_type(ShahinType::Optional(Box::new(ShahinType::Unknown)));
        }

        // Default to Number
        self.semantic.number_type()
    }

    /// Lower an expression to an operand
    fn lower_expression(
        &mut self,
        expr: &dyn Expression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let any = expr.as_any();

        // Handle different expression types
        if let Some(int_lit) = any.downcast_ref::<IntegerLiteral>() {
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(int_lit.value)),
                block,
            );
        }
        if let Some(string_lit) = any.downcast_ref::<StringLiteral>() {
            return (
                Operand::Constant(
                    self.semantic.string_type(),
                    Constant::String(string_lit.value.clone()),
                ),
                block,
            );
        }
        if let Some(bool_lit) = any.downcast_ref::<BooleanLiteral>() {
            return (
                Operand::Constant(
                    self.semantic.boolean_type(),
                    Constant::Int(if bool_lit.value { 1 } else { 0 }),
                ),
                block,
            );
        }
        if let Some(float_lit) = any.downcast_ref::<FloatLiteral>() {
            return (
                Operand::Constant(self.semantic.float_type(), Constant::Float(float_lit.value)),
                block,
            );
        }
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            // First, try to find as a local variable.
            // Lowering always returns a copy; consuming contexts decide when to move.
            if let Some(local_id) = self.lookup_var(&ident.value) {
                let ty = if local_id < mir.locals.len() {
                    mir.locals[local_id].ty
                } else {
                    self.semantic.number_type()
                };
                return (Operand::Copy(ty, Place::local_only(local_id)), block);
            }

            // If not found as local variable, check if it's a field of 'self' (ذات/هذا)
            // This handles the case where struct fields are accessed directly in method body
            let field_name = ident.value.clone();
            if let Some(self_local_id) = self.lookup_var("ذات") {
                // Found 'self', check if the field exists in the struct
                if self_local_id < mir.locals.len() {
                    let local = &mir.locals[self_local_id];
                    if let Some(mut ty) = self.type_of(local.ty) {
                        // Dereference if needed
                        while let ShahinType::Ref(inner, _) = &ty {
                            ty = *inner.clone();
                        }

                        // Check if it's a struct and has this field
                        if let ShahinType::Struct(_, fields) = &ty {
                            // Check if field exists
                            for (name, field_type) in fields {
                                if name == &field_name {
                                    // Found the field! Generate FieldAccess
                                    let self_place = Place::local_only(self_local_id);

                                    // Create a new local for the field access result
                                    let local_id = self.next_local_id;
                                    self.next_local_id += 1;
                                    let type_id = self.intern_type(field_type.clone());
                                    mir.add_local(type_id, Mutability::Immutable, None);
                                    let place = Place::local_only(local_id);

                                    if let Some(b) = mir.blocks.get_mut(block) {
                                        b.push_instruction(Instruction::Assign(
                                            place.clone(),
                                            Rvalue::FieldAccess {
                                                result_ty: type_id,
                                                object: Operand::Copy(
                                                    mir.locals[self_local_id].ty,
                                                    self_place,
                                                ),
                                                field: field_name.clone(),
                                                struct_type: "".to_string(), // Will be resolved later
                                            },
                                        ));
                                    }

                                    return (Operand::Copy(type_id, place), block);
                                }
                            }
                        }

                        // Also handle Generic type (e.g., حاوية<عدد>)
                        if let ShahinType::Generic(struct_name, type_args) = &ty {
                            // Look up in instantiated_struct_types which has fully substituted field types
                            // Try different key formats - the instantiated type might have a different name
                            let mut found_inst_type: Option<&ShahinType> = None;
                            let mut found_inst_name: String = struct_name.clone();

                            // Try direct lookup first
                            if let Some(inst_type) = self.instantiated_struct_types.get(struct_name)
                            {
                                found_inst_type = Some(inst_type);
                            }

                            // If not found, try to find by matching type args
                            if found_inst_type.is_none() {
                                for (inst_name, inst_ty) in &self.instantiated_struct_types {
                                    if let ShahinType::Generic(inst_gen_name, inst_args) = inst_ty {
                                        if *inst_gen_name == *struct_name
                                            && *inst_args == *type_args
                                        {
                                            found_inst_type = Some(inst_ty);
                                            found_inst_name = inst_name.clone();
                                            break;
                                        }
                                    }
                                }
                            }

                            if let Some(inst_type) = found_inst_type {
                                if let ShahinType::Struct(_, fields) = inst_type {
                                    for (name, field_type) in fields {
                                        if name == &field_name {
                                            let self_place = Place::local_only(self_local_id);

                                            let local_id = self.next_local_id;
                                            self.next_local_id += 1;
                                            let type_id = self.intern_type(field_type.clone());
                                            mir.add_local(type_id, Mutability::Immutable, None);
                                            let place = Place::local_only(local_id);

                                            if let Some(b) = mir.blocks.get_mut(block) {
                                                b.push_instruction(Instruction::Assign(
                                                    place.clone(),
                                                    Rvalue::FieldAccess {
                                                        result_ty: type_id,
                                                        object: Operand::Copy(
                                                            mir.locals[self_local_id].ty,
                                                            self_place,
                                                        ),
                                                        field: field_name.clone(),
                                                        struct_type: found_inst_name.clone(),
                                                    },
                                                ));
                                            }

                                            return (Operand::Copy(type_id, place), block);
                                        }
                                    }
                                }
                            }

                            // Fallback: try to use type args directly for simple substitution
                            // This handles the case where we have Generic("حاوية", [Number])
                            // and need to find field "عنصر" which corresponds to the first type param
                            // But this requires knowing which field corresponds to which param
                            // For now, just try to get from first type arg if there's only one field
                            if type_args.len() == 1 {
                                let concrete_type = &type_args[0];

                                let self_place = Place::local_only(self_local_id);

                                let local_id = self.next_local_id;
                                self.next_local_id += 1;
                                let type_id = self.intern_type(concrete_type.clone());
                                mir.add_local(type_id, Mutability::Immutable, None);
                                let place = Place::local_only(local_id);

                                if let Some(b) = mir.blocks.get_mut(block) {
                                    b.push_instruction(Instruction::Assign(
                                        place.clone(),
                                        Rvalue::FieldAccess {
                                            result_ty: type_id,
                                            object: Operand::Copy(
                                                mir.locals[self_local_id].ty,
                                                self_place,
                                            ),
                                            field: field_name.clone(),
                                            struct_type: struct_name.clone(),
                                        },
                                    ));
                                }

                                return (Operand::Copy(type_id, place), block);
                            }
                        }
                    }
                }
            }
        }
        // Handle reference expressions: &x, &mut x, &s.x, &mut s.x
        if let Some(ref_expr) = any.downcast_ref::<ReferenceExpression>() {
            let inner_expr = &ref_expr.expression;
            let inner_any = inner_expr.as_any();
            let borrow_kind = if ref_expr.is_mutable {
                BorrowKind::Mutable
            } else {
                BorrowKind::Shared
            };

            // Try to get the identifier from the inner expression
            if let Some(inner_ident) = inner_any.downcast_ref::<Identifier>() {
                if let Some(local_id) = self.lookup_var(&inner_ident.value) {
                    let place = Place::local_only(local_id);
                    let inner_type = mir
                        .locals
                        .get(local_id)
                        .and_then(|d| self.type_of(d.ty))
                        .unwrap_or(ShahinType::Number);

                    let ref_local_id = self.next_local_id;
                    self.next_local_id += 1;

                    let ref_type = self
                        .intern_type(ShahinType::Ref(Box::new(inner_type), ref_expr.is_mutable));
                    mir.add_local(ref_type, Mutability::Immutable, None);
                    let ref_place = Place::local_only(ref_local_id);

                    let borrow_place = place.clone();
                    let instruction = Instruction::Assign(
                        ref_place.clone(),
                        Rvalue::Borrow(ref_type, borrow_kind, place),
                    );

                    if let Some(b) = mir.blocks.get_mut(block) {
                        let stmt_idx = b.instructions.len();
                        b.push_instruction(instruction);
                        self.register_borrow(
                            mir,
                            borrow_kind,
                            borrow_place,
                            block,
                            stmt_idx,
                            Some(&ref_expr.span),
                        );
                    }

                    return (Operand::Copy(ref_type, ref_place), block);
                }
            }

            // Handle &s.x and &mut s.x — borrow a struct field (split-borrow support)
            if let Some(field_access) = inner_any.downcast_ref::<FieldAccess>() {
                if let Some(inner_ident) = field_access.object.as_any().downcast_ref::<Identifier>()
                {
                    if let Some(local_id) = self.lookup_var(&inner_ident.value) {
                        let struct_name = self
                            .get_struct_name(field_access.object.as_ref(), mir)
                            .unwrap_or_default();
                        let field_name = &field_access.field.value;

                        // Find the field index in the struct
                        if let Some(type_id) = self.lookup_by_name(&struct_name) {
                            if let Some(fields) = self.struct_fields(type_id) {
                                if let Some(field_idx) =
                                    fields.iter().position(|(n, _)| n == field_name)
                                {
                                    let field_type = fields[field_idx].1.clone();
                                    let ref_type = self.intern_type(ShahinType::Ref(
                                        Box::new(field_type),
                                        ref_expr.is_mutable,
                                    ));

                                    let ref_local_id = self.next_local_id;
                                    self.next_local_id += 1;
                                    mir.add_local(ref_type, Mutability::Immutable, None);
                                    let ref_place = Place::local_only(ref_local_id);

                                    // Create the borrowed place with field projection
                                    let borrow_place = Place::Local {
                                        local: local_id,
                                        projection: vec![Projection::Field(field_idx as FieldId)],
                                    };

                                    let instruction = Instruction::Assign(
                                        ref_place.clone(),
                                        Rvalue::Borrow(ref_type, borrow_kind, borrow_place.clone()),
                                    );

                                    if let Some(b) = mir.blocks.get_mut(block) {
                                        let stmt_idx = b.instructions.len();
                                        b.push_instruction(instruction);
                                        self.register_borrow(
                                            mir,
                                            borrow_kind,
                                            borrow_place,
                                            block,
                                            stmt_idx,
                                            Some(&ref_expr.span),
                                        );
                                    }

                                    return (Operand::Copy(ref_type, ref_place), block);
                                }
                            }
                        }
                    }
                }
            }

            // D-8 M2: an element borrow is nameable — lower it as a real place
            // and hand the reference back as an operand.
            if let Some((next, ref_local)) = self.lower_element_borrow(
                inner_expr.as_ref(),
                ref_expr.is_mutable,
                &ref_expr.span,
                mir,
                block,
            ) {
                let ref_type = mir.locals[ref_local].ty;
                return (Operand::Copy(ref_type, Place::local_only(ref_local)), next);
            }

            // D-8: no place this carrier can name. Returning the integer 0 here
            // used to compile `&م[i]` in expression position as a silent zero;
            // refuse the artifact instead.
            self.emit_unsupported_borrow_place(inner_expr.as_ref(), ref_expr.is_mutable);
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                block,
            );
        }
        if let Some(infix) = any.downcast_ref::<InfixExpression>() {
            return self.lower_infix_expression(infix, mir, block);
        }
        if let Some(call) = any.downcast_ref::<CallExpression>() {
            return self.lower_call_expression(call, mir, block);
        }
        if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            return self.lower_if_expression(if_expr, mir, block);
        }
        if let Some(cond_expr) = any.downcast_ref::<ConditionalExpression>() {
            return self.lower_conditional_expression(cond_expr, mir, block);
        }
        if let Some(if_let_expr) = any.downcast_ref::<IfLetExpression>() {
            return self.lower_if_let_expression(if_let_expr, mir, block);
        }
        if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            let new_block = self.lower_while_expression(while_expr, mir, block);
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                new_block,
            ); // While returns void/0
        }
        if let Some(while_let_expr) = any.downcast_ref::<WhileLetExpression>() {
            let new_block = self.lower_while_let_expression(while_let_expr, mir, block);
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                new_block,
            ); // WhileLet returns void/0
        }
        if let Some(repeat_expr) = any.downcast_ref::<RepeatExpression>() {
            let new_block = self.lower_repeat_expression(repeat_expr, mir, block);
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                new_block,
            ); // Repeat returns void/0
        }
        if let Some(loop_expr) = any.downcast_ref::<LoopExpression>() {
            // `LoopExpression` exists after `normalizer::normalize_program`.
            // The legacy lowering handles it by converting to the equivalent
            // `WhileExpression` / `RepeatExpression` and lowering that.
            match &loop_expr.kind {
                LoopKind::While(cond) => {
                    let while_expr = WhileExpression {
                        token: loop_expr.token.clone(),
                        condition: cond.clone(),
                        body: loop_expr.body.clone(),
                        span: loop_expr.span,
                    };
                    let new_block = self.lower_while_expression(&while_expr, mir, block);
                    return (
                        Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                        new_block,
                    );
                }
                LoopKind::Repeat(count) => {
                    let repeat_expr = RepeatExpression {
                        token: loop_expr.token.clone(),
                        count: count.clone(),
                        body: loop_expr.body.clone(),
                        span: loop_expr.span,
                    };
                    let new_block = self.lower_repeat_expression(&repeat_expr, mir, block);
                    return (
                        Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                        new_block,
                    );
                }
            }
        }
        if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
            return self.lower_match_expression(match_expr, mir, block);
        }

        if let Some(array_expr) = any.downcast_ref::<ArrayLiteral>() {
            return self.lower_array_literal(array_expr, mir, block, None);
        }
        if let Some(index_expr) = any.downcast_ref::<IndexExpression>() {
            return self.lower_index_expression(index_expr, mir, block, None);
        }
        if let Some(struct_expr) = any.downcast_ref::<StructLiteral>() {
            return self.lower_struct_literal(struct_expr, mir, block, None);
        }
        if let Some(field_expr) = any.downcast_ref::<FieldAccess>() {
            return self.lower_field_access(field_expr, mir, block);
        }
        if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            return self.lower_method_call(method_call, mir, block);
        }
        if let Some(enum_ctor) = any.downcast_ref::<EnumConstructor>() {
            return self.lower_enum_constructor(enum_ctor, mir, block);
        }
        if let Some(enum_variant) = any.downcast_ref::<EnumVariantAccess>() {
            // Get the variant index from the type context
            let enum_name = &enum_variant.enum_type.value;
            let variant_name = &enum_variant.variant.value;

            // Look up the enum in the type context to find the variant index
            if let Some(type_id) = self.lookup_by_name(enum_name) {
                if let Some(ShahinType::Enum(_, variants)) = self.type_of(type_id) {
                    for (index, variant) in variants.iter().enumerate() {
                        if variant.name == *variant_name {
                            return (
                                Operand::Constant(
                                    self.semantic.number_type(),
                                    Constant::Int(index as i64),
                                ),
                                block,
                            );
                        }
                    }
                }
            }
            // Fallback: return 0
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                block,
            );
        }
        // Handle dereference expressions: *ptr
        if let Some(deref_expr) = any.downcast_ref::<DereferenceExpression>() {
            // Get the expression being dereferenced
            let inner_expr = &deref_expr.expression;
            let inner_any = inner_expr.as_any();

            // Handle dereference assignment: *ptr = value
            // AST: Dereference(Infix(=, ptr, value))
            if let Some(infix) = inner_any.downcast_ref::<InfixExpression>() {
                if infix.operator == "=" {
                    if let Some(inner_ident) = infix.left.as_any().downcast_ref::<Identifier>() {
                        if let Some(ptr_local_id) = self.lookup_var(&inner_ident.value) {
                            let (right_op, b2) =
                                self.lower_expression(infix.right.as_ref(), mir, block);
                            let dest_place = Place::Local {
                                local: ptr_local_id,
                                projection: vec![Projection::Deref],
                            };
                            if let Some(b) = mir.blocks.get_mut(b2) {
                                b.push_instruction(Instruction::Assign(
                                    dest_place.clone(),
                                    Rvalue::Use(self.semantic.number_type(), right_op.clone()),
                                ));
                            }
                            return (right_op, b2);
                        }
                    }
                }
            }

            // Try to get the identifier from the inner expression
            if let Some(inner_ident) = inner_any.downcast_ref::<Identifier>() {
                if let Some(local_id) = self.lookup_var(&inner_ident.value) {
                    // For dereference, we need to create a temporary local to hold the result
                    // Use Number type as default (can be improved with proper type inference)
                    let result_local_id = self.next_local_id;
                    self.next_local_id += 1;

                    // Add the result local to MIR - use Number type
                    let var_type = self.semantic.number_type();
                    mir.add_local(var_type, Mutability::Immutable, None);
                    let result_place = Place::local_only(result_local_id);

                    // The place we're dereferencing (the pointer)
                    let pointer_place = Place::local_only(local_id);

                    // Create the dereference instruction
                    let instruction = Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Dereference(var_type, pointer_place),
                    );

                    if let Some(b) = mir.blocks.get_mut(block) {
                        b.push_instruction(instruction);
                    }

                    // Return the result as an operand
                    return (Operand::Copy(var_type, result_place), block);
                }
            }
            // If we can't find the variable, return 0
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                block,
            );
        }

        // Handle ClosureLiteral (lambda/closure expression)
        if let Some(closure) = any.downcast_ref::<ClosureLiteral>() {
            return self.lower_closure_literal(closure, mir, block);
        }

        // Handle Try-Catch expression
        if let Some(try_catch) = any.downcast_ref::<TryCatchExpression>() {
            return self.lower_try_catch_expression(try_catch, mir, block);
        }

        // Handle Throw expression
        if let Some(throw) = any.downcast_ref::<ThrowExpression>() {
            return self.lower_throw_expression(throw, mir, block);
        }

        // Builtin `بعض(ق)` / `لا_شيء` → the canonical tagged aggregate
        // (`enum_خيار<…>`). Without these arms both fell through the catch-all
        // below and compiled as the integer 0, so an Option-returning function
        // returned an untagged zero and no arm could ever observe `بعض`.
        if let Some(some_expr) = any.downcast_ref::<SomeExpression>() {
            return self.lower_builtin_option_ctor(Some(some_expr.value.as_ref()), mir, block);
        }
        if any.downcast_ref::<NoneExpression>().is_some() {
            return self.lower_builtin_option_ctor(None, mir, block);
        }

        // Handle Question expression (? operator)
        if let Some(question) = any.downcast_ref::<QuestionExpression>() {
            return self.lower_question_expression(question, mir, block);
        }

        // Handle cast expression (`expr كـ Type` / `expr كـ_غير_آمن Type`).
        // The analyzer already validated the transition (including the
        // borrow→raw-pointer provenance ban); lowering must carry the value
        // through a real `Cast`, never replace it with the placeholder zero.
        if let Some(cast) = any.downcast_ref::<CastExpression>() {
            let (operand, current_block) =
                self.lower_expression(cast.expression.as_ref(), mir, block);
            let target_ty = self.resolve_type_identifier(&cast.target_type);
            let target_tid = self.intern_type(target_ty);
            let result_local = self.next_local_id;
            self.next_local_id += 1;
            mir.add_local(target_tid, Mutability::Immutable, None);
            let result_place = Place::local_only(result_local);
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Cast(target_tid, operand, target_tid),
                ));
            }
            return (Operand::Copy(target_tid, result_place), current_block);
        }

        // Handle PrefixExpression (!, -, ~, * operators)
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                // Dereference expression: *ptr
                let (ptr_op, ptr_block) = self.lower_expression(prefix.right.as_ref(), mir, block);
                // Resolve the pointed-to type from the operand's reference type.
                // Note: function parameters of type `&T` are resolved to
                // `ShahinType::Pointer(Box::new(T))` in MIR (see
                // resolve_type_identifier), while borrows created inline are
                // `ShahinType::Ref(Box::new(T), _)` — unwrap both.
                let deref_ty = match &ptr_op {
                    Operand::Copy(_, p) | Operand::Move(_, p) => {
                        if p.local() < mir.locals.len() {
                            match self.type_of(mir.locals[p.local()].ty) {
                                Some(ShahinType::Ref(inner, _)) => Some(*inner),
                                Some(ShahinType::Pointer(inner)) => Some(*inner),
                                _ => None,
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
                .unwrap_or(ShahinType::Number);
                let deref_type_id = self.intern_type(deref_ty);
                let deref_local = self.next_local_id;
                self.next_local_id += 1;
                mir.add_local(deref_type_id, Mutability::Mutable, None);
                let deref_place = Place::local_only(deref_local);
                let instr = match &ptr_op {
                    Operand::Copy(_, p) | Operand::Move(_, p) => Instruction::Assign(
                        deref_place.clone(),
                        Rvalue::Dereference(deref_type_id, p.clone()),
                    ),
                    _ => Instruction::Assign(
                        deref_place.clone(),
                        Rvalue::Use(
                            deref_type_id,
                            Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                        ),
                    ),
                };
                if let Some(b) = mir.blocks.get_mut(ptr_block) {
                    b.push_instruction(instr);
                }
                return (Operand::Copy(deref_type_id, deref_place), ptr_block);
            }
            let (right_op, right_block) = self.lower_expression(prefix.right.as_ref(), mir, block);
            let result_local_id = self.next_local_id;
            self.next_local_id += 1;
            let result_type = self.semantic.number_type();
            mir.add_local(result_type, Mutability::Mutable, None);
            let result_place = Place::local_only(result_local_id);

            if let Some(b) = mir.blocks.get_mut(right_block) {
                match prefix.operator.as_str() {
                    "!" => {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::UnaryOp(result_type, UnaryOp::Not, right_op),
                        ));
                    }
                    "-" => {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::UnaryOp(result_type, UnaryOp::Neg, right_op),
                        ));
                    }
                    "~" => {
                        // Bitwise NOT: value XOR -1
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::BinaryOp(
                                result_type,
                                BinaryOp::Xor,
                                right_op,
                                Operand::Constant(self.semantic.number_type(), Constant::Int(-1)),
                            ),
                        ));
                    }
                    _ => {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::Use(
                                result_type,
                                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                            ),
                        ));
                    }
                }
            }

            return (Operand::Copy(result_type, result_place), right_block);
        }

        // Handle BlockExpression (blocks as expressions)
        if let Some(block_expr) = any.downcast_ref::<BlockExpression>() {
            return self.lower_block_statement(&block_expr.block, mir, block);
        }

        // For other expressions, return 0 as placeholder
        (
            Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
            block,
        )
    }

    /// Lower a Try-Catch expression to MIR
    fn lower_try_catch_expression(
        &mut self,
        expr: &TryCatchExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Create blocks for try body, catch body, merge point, and cleanup
        let try_block = mir.add_block();
        let catch_block = mir.add_block();
        let merge_block = mir.add_block();
        let cleanup_block = mir.add_block();

        // Create a local to hold the result of the try-catch expression
        let result_local_id = self.next_local_id;
        self.next_local_id += 1;
        let result_type = self.semantic.number_type();
        mir.add_local(result_type, Mutability::Mutable, None);
        let result_place = Place::local_only(result_local_id);

        // FIRST: Jump from current block to try block
        // FIRST: Create the catch variable local BEFORE setting try_catch_info
        // so that throw expressions can reference it
        let catch_local_id = self.next_local_id;
        self.next_local_id += 1;
        let catch_var_type = self.semantic.string_type();
        mir.add_local(
            catch_var_type,
            Mutability::Mutable,
            Some(expr.catch_var.value.clone()),
        );

        if let Some(b) = mir.blocks.get_mut(block) {
            b.terminator = Terminator::Goto(try_block);
        }

        // Track which locals are defined in the try block (for stack unwinding)
        // We record the local count at the start of try block, then collect all new locals
        let old_in_try = self.in_try_block;
        let old_try_catch_info = self.try_catch_info;
        self.in_try_block = true;
        // Set the try-catch info so throw expressions can find the catch/cleanup blocks
        self.try_catch_info = Some((catch_block, cleanup_block, merge_block, catch_local_id));
        let locals_before_try = self.next_local_id;

        // First, lower the try body
        let (try_result, try_end_block) =
            self.lower_block_statement(&expr.try_block, mir, try_block);

        // Get all locals that were created in the try block
        let try_locals: Vec<LocalId> = (locals_before_try..self.next_local_id).collect();

        // Store the cleanup locals for potential Throw expressions inside try
        // We'll populate this when we encounter throws
        for local_id in &try_locals {
            self.try_block_locals.insert(*local_id);
        }

        // Restore previous state
        self.in_try_block = old_in_try;
        self.try_catch_info = old_try_catch_info;

        // Generate: Store result from try, then jump to merge
        if let Some(b) = mir.blocks.get_mut(try_end_block) {
            // Store the try result
            b.push_instruction(Instruction::Assign(
                result_place.clone(),
                Rvalue::Use(result_type, try_result),
            ));
            b.terminator = Terminator::Goto(merge_block);
        }

        // Set up the catch block
        // catch_local_id was already reserved and added before the try body
        if let Some(b) = mir.blocks.get_mut(catch_block) {
            b.push_instruction(Instruction::StorageLive(catch_local_id));
            // Dummy init for ownership tracking — Throw IR codegen overwrites alloca
            let catch_place = Place::local_only(catch_local_id);
            b.push_instruction(Instruction::Assign(
                catch_place,
                Rvalue::Use(
                    catch_var_type,
                    Operand::Constant(catch_var_type, Constant::String(String::new())),
                ),
            ));
        }

        // Also init in the try block (before any throw) so the catch variable
        // is initialized on the normal (no-throw) path too. This satisfies
        // ownership tracking which would otherwise see a Drop of uninitialized
        // variable from the return block reachable via the try path.
        if let Some(b) = mir.blocks.get_mut(try_block) {
            let catch_place = Place::local_only(catch_local_id);
            b.push_instruction(Instruction::Assign(
                catch_place,
                Rvalue::Use(
                    catch_var_type,
                    Operand::Constant(catch_var_type, Constant::String(String::new())),
                ),
            ));
        }

        // Add catch variable to current scope
        self.define_var(expr.catch_var.value.clone(), catch_local_id);

        // Lower the catch body
        let (catch_result, catch_end_block) =
            self.lower_block_statement(&expr.catch_block, mir, catch_block);

        // Generate: Store result from catch, then jump to merge
        if let Some(b) = mir.blocks.get_mut(catch_end_block) {
            b.push_instruction(Instruction::Assign(
                result_place.clone(),
                Rvalue::Use(result_type, catch_result),
            ));
            b.terminator = Terminator::Goto(merge_block);
        }

        // Generate the cleanup block that drops try locals and jumps to catch
        // This is the "stack unwinding" path
        // First collect which locals need drops to avoid borrow issues
        let locals_to_drop: Vec<LocalId> = try_locals
            .iter()
            .filter(|&&local_id| {
                !self.moved_locals.contains(&local_id) && self.needs_drop(local_id, mir)
            })
            .cloned()
            .collect();

        for local_id in &try_locals {
            if let Some(b) = mir.blocks.get_mut(cleanup_block) {
                // Only drop if it was in our drop list
                if locals_to_drop.contains(local_id) {
                    b.push_instruction(Instruction::Drop(
                        Place::local_only(*local_id),
                        crate::mir::DROP_ID_UNASSIGNED,
                    ));
                }
            }
        }

        // Jump from cleanup to catch block
        if let Some(b) = mir.blocks.get_mut(cleanup_block) {
            b.terminator = Terminator::Goto(catch_block);
        }

        // Store the cleanup block info in the try_block_locals for Throw to use
        self.try_block_locals = try_locals.into_iter().collect();

        // Return the result from the result local
        let result_operand = Operand::Copy(result_type, result_place);

        (result_operand, merge_block)
    }

    /// Lower a Question expression (? operator) to MIR
    /// The ? operator unwraps Result/Option and returns early on Err/None
    ///
    /// Implementation:
    /// 1. Extract the tag from the enum using FieldAccess
    /// 2. Use SwitchInt to check the tag (0 = success, 1 = failure)
    /// 3. On failure: generate Return with error value
    /// 4. On success: extract the value and continue
    fn lower_question_expression(
        &mut self,
        expr: &QuestionExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Lower the inner expression first
        let (inner_operand, current_block) =
            self.lower_expression(expr.expression.as_ref(), mir, block);

        // Try to get the enum type from the expression
        let enum_name = self.infer_enum_name_from_expression(expr.expression.as_ref(), mir);

        if let Some(enum_name) = enum_name {
            // This is an enum - implement error propagation

            // Create blocks for success and error paths
            let success_block = mir.add_block();
            let error_block = mir.add_block();
            let merge_block = mir.add_block();

            // Create a local to store the tag
            let tag_local_id = self.next_local_id;
            self.next_local_id += 1;
            let tag_type = self.semantic.number_type();
            mir.add_local(tag_type, Mutability::Immutable, None);
            let tag_place = Place::local_only(tag_local_id);

            // Extract tag from enum (first field is tag)
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.push_instruction(Instruction::Assign(
                    tag_place.clone(),
                    Rvalue::FieldAccess {
                        result_ty: tag_type,
                        object: inner_operand.clone(),
                        field: "tag".to_string(),
                        struct_type: format!("enum_{}", enum_name),
                    },
                ));
            }

            // Use SwitchInt to check the tag
            // tag 0 = success (Ok/Some), tag 1 = error (Err/None)
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::SwitchInt {
                    discr: Operand::Copy(tag_type, tag_place),
                    targets: vec![(1, error_block)], // On error (tag=1), go to error block
                    otherwise: success_block,        // On success (tag=0), continue
                };
            }

            // In error block: return the error value (the enum itself)
            // The error value is already in inner_operand, just return it
            if let Some(b) = mir.blocks.get_mut(error_block) {
                b.terminator = Terminator::Return {
                    value: Some(inner_operand.clone()),
                };
            }

            // Create value local outside the block borrow
            let value_local_id = self.next_local_id;
            self.next_local_id += 1;
            let value_type = self.semantic.number_type();
            mir.add_local(value_type, Mutability::Immutable, None);
            let value_place = Place::local_only(value_local_id);

            // In success block: extract the value and continue
            if let Some(b) = mir.blocks.get_mut(success_block) {
                // Extract value from enum (second field)
                b.push_instruction(Instruction::Assign(
                    value_place.clone(),
                    Rvalue::FieldAccess {
                        result_ty: value_type,
                        object: inner_operand.clone(),
                        field: "value".to_string(),
                        struct_type: format!("enum_{}", enum_name),
                    },
                ));

                // Continue to merge block
                b.terminator = Terminator::Goto(merge_block);
            }

            // Return from merge block with the unwrapped value. A fresh temp
            // (single-use) — Copy, not Move: there is no canonical transfer
            // here (AO-OWNERSHIP-SECURITY, Path B false-Move elimination).
            let result_operand = Operand::Copy(value_type, Place::local_only(value_local_id));
            (result_operand, merge_block)
        } else {
            // Not an enum or couldn't determine type - pass through
            (inner_operand, current_block)
        }
    }

    /// Helper to infer enum name from expression
    fn infer_enum_name_from_expression(
        &self,
        expr: &dyn Expression,
        mir: &MirFunction,
    ) -> Option<String> {
        let any = expr.as_any();

        // Check if it's a method call (enum constructor like Result::Ok(...))
        if let Some(call) = any.downcast_ref::<MethodCall>() {
            let object_any = call.object.as_ref().as_any();
            if let Some(ident) = object_any.downcast_ref::<Identifier>() {
                let name = ident.value.clone();
                let normalized = name.replace('\u{0647}', "\u{0629}");

                // Check if it's an enum type
                if let Some(type_id) = self.lookup_by_name(&normalized) {
                    if let Some(ShahinType::Enum(n, _)) = self.type_of(type_id) {
                        return Some(n.clone());
                    }
                }
                if let Some(type_id) = self.lookup_by_name(&name) {
                    if let Some(ShahinType::Enum(n, _)) = self.type_of(type_id) {
                        return Some(n.clone());
                    }
                }
            }

            // Check if it's a function call that returns an enum
            // Try to get the function name from the call
            // MethodCall has 'method' field, not 'name'
            if let Some(call) = any.downcast_ref::<MethodCall>() {
                // The method name is in call.method.value
                let method_name = &call.method.value;
                // Look up the return type from function_return_types
                // Try different forms of the function name
                let name_variants = vec![method_name.clone(), format!("w_{}", method_name)];

                for fn_name in name_variants {
                    if let Some(ret_type) = self.function_return_types.get(&fn_name) {
                        if let ShahinType::Enum(n, _) = ret_type {
                            return Some(n.clone());
                        }
                    }
                }
            }
        }

        // Check if it's a function call expression (CallExpression)
        if let Some(call_expr) = any.downcast_ref::<CallExpression>() {
            let func_any = call_expr.function.as_ref().as_any();
            if let Some(ident) = func_any.downcast_ref::<Identifier>() {
                let func_name = &ident.value;

                // Try different forms of the function name
                let name_variants = vec![func_name.clone(), format!("w_{}", func_name)];

                for fn_name in name_variants {
                    if let Some(ret_type) = self.function_return_types.get(&fn_name) {
                        if let ShahinType::Enum(n, _) = ret_type {
                            return Some(n.clone());
                        }
                    }
                }
            }
        }

        // Check if it's an identifier (variable of enum type)
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            if let Some(local_id) = self.lookup_var(&ident.value) {
                // Look up the variable type from MIR locals
                if let Some(local_decl) = mir.locals.get(local_id) {
                    let type_id = local_decl.ty;
                    if let Some(shahin_type) = self.type_of(type_id) {
                        if let ShahinType::Enum(name, _) = shahin_type {
                            return Some(name.clone());
                        }
                    }
                }
            }
        }

        None
    }

    /// Lower a Throw expression to MIR with proper stack unwinding
    fn lower_throw_expression(
        &mut self,
        expr: &ThrowExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Lower the value being thrown
        // Box<dyn Expression> can be passed directly as it implements AsRef<Expression>
        let value_expr = expr.value.as_ref();
        let (value_operand, current_block) = self.lower_expression(value_expr, mir, block);

        // If we're in a try block, we need to generate cleanup code
        if self.in_try_block {
            // Use the catch block from the enclosing try-catch
            // self.try_catch_info contains (catch_block, cleanup_block, merge_block)
            if let Some((catch_block, cleanup_block, _merge_block, catch_local_id)) =
                self.try_catch_info
            {
                // Generate the throw terminator that goes to the existing cleanup
                if let Some(b) = mir.blocks.get_mut(current_block) {
                    b.terminator = Terminator::Throw {
                        value: value_operand,
                        catch_block,
                        cleanup_block,
                        catch_local_id,
                    };
                }

                // Return a dummy operand - won't be used since we throw
                return (
                    Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                    cleanup_block,
                );
            } else {
                // No try-catch info - shouldn't happen but handle gracefully
                if let Some(b) = mir.blocks.get_mut(current_block) {
                    b.terminator = Terminator::Unreachable;
                }
                return (
                    Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                    current_block,
                );
            }
        } else {
            // Not in a try block - this is an unhandled exception
            // For now, treat as unreachable (panic)
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::Unreachable;
            }
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                current_block,
            );
        }
    }

    /// Lower a closure/lambda expression to MIR
    fn lower_closure_literal(
        &mut self,
        closure: &ClosureLiteral,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Generate a unique name for the closure function
        // Use w_ prefix to match how other functions are sanitized
        let closure_id = self.closure_counter;
        self.closure_counter += 1;
        let closure_name = format!("w_closure_{}", closure_id);

        // Create a new MIR function for the closure body
        let mut closure_mir = MirFunction::new();
        closure_mir.name = Some(closure_name.clone());
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            {
                eprintln!(
                    "[BUILD] {}:{} name={:?} params={} locals={}",
                    file!(),
                    line!() - 1,
                    closure_mir.name,
                    closure_mir.param_count,
                    closure_mir.locals.len()
                );
            }
        }
        // Count both captures and explicit parameters — captures become function params
        let total_captures = closure.captures.borrow().len();
        closure_mir.param_count = total_captures + closure.parameters.len();

        let entry = closure_mir.add_block();
        closure_mir.entry = entry;

        // Save state for nested closure support, then reset for this closure
        let saved_var_map_stack = self.var_map_stack.clone();
        // D2-C2/D2-C3: the scope bookkeeping must travel with `var_map_stack`, or the
        // enclosing function's drop accounting is silently erased by a closure.
        let saved_scope_locals = self.scope_locals.clone();
        let saved_scope_dropped = self.scope_dropped.clone();
        let saved_loop_scope_base = self.loop_scope_base.clone();
        let saved_next_local_id = self.next_local_id;
        let saved_moved_locals = self.moved_locals.clone();
        let saved_definitely_moved_locals = self.definitely_moved_locals.clone();
        let saved_move_data = std::mem::replace(&mut self.move_data, MoveData::new());

        // DEBT-E2E-01: a capture's type must be read while the enclosing scope
        // is still live. `reset_scopes()` below clears `var_map_stack`, so
        // resolving the capture name afterwards silently missed the binding,
        // fell through to `ShahinType::Number`, and the closure's local was
        // declared `Number` for a struct — the field read then arrived at codegen
        // as `struct_type: "Unknown"` with no layout to ask about.
        let capture_types: Vec<(String, ShahinType)> = closure
            .captures
            .borrow()
            .iter()
            .map(|c| (c.name.clone(), capture_actual_type(self, &c.name, mir)))
            .collect();

        self.reset_scopes();
        self.next_local_id = 0;

        // إضافة المتغيرات الملتقطة كـ parameters في دالة closure
        // Borrow/MutBorrow → يمرر reference (مؤشر) ثم إلغاء المرجع داخل closure
        // Move → يمرر القيمة بنقل الملكية (Operand::Move من المتصل)
        // دالة مساعدة للحصول على النوع الحقيقي للمتغير الملتقط من الدالة الأم
        fn capture_actual_type(gen: &AstToMir, name: &str, parent_mir: &MirFunction) -> ShahinType {
            if let Some(local_id) = gen.lookup_var(name) {
                if local_id < parent_mir.locals.len() {
                    let type_id = parent_mir.locals[local_id].ty;
                    if let Some(ty) = gen.type_of(type_id) {
                        return ty;
                    }
                }
            }
            ShahinType::Number
        }

        let mut deref_instrs: Vec<(LocalId, LocalId, CaptureMode)> = Vec::new(); // (ptr_local, val_local, mode)
        for (capture, (cap_name, cap_type)) in
            closure.captures.borrow().iter().zip(capture_types.iter())
        {
            debug_assert_eq!(capture.name, *cap_name);
            let actual_type = cap_type.clone();
            match capture.mode {
                CaptureMode::Borrow | CaptureMode::MutBorrow => {
                    // 1. المعامل: مؤشر إلى المتغير (ptr param)
                    let ptr_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    let ptr_type =
                        self.intern_type(ShahinType::Pointer(Box::new(actual_type.clone())));
                    let ptr_mut = match capture.mode {
                        CaptureMode::MutBorrow => Mutability::Mutable,
                        _ => Mutability::Immutable,
                    };
                    closure_mir.add_local(ptr_type, ptr_mut, Some(format!("{}_ptr", capture.name)));

                    // 2. متغير محلي للقيمة بعد إلغاء المرجع
                    let val_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    let val_type = self.intern_type(actual_type);
                    closure_mir.add_local(
                        val_type,
                        Mutability::Immutable,
                        Some(capture.name.clone()),
                    );

                    // 3. ربط اسم الـ capture بالمتغير المحلي (وليس المؤشر)
                    self.define_var(capture.name.clone(), val_local_id);

                    // 4. تسجيل تعليمة إلغاء المرجع للإدراج لاحقاً
                    deref_instrs.push((ptr_local_id, val_local_id, capture.mode));

                    println!(
                        "  [Closure Capture] متغير مُلتقط '{}' (ptr_local={}, val_local={}, mode={:?}) كـ reference في closure",
                        capture.name, ptr_local_id, val_local_id, capture.mode
                    );
                }
                CaptureMode::Move => {
                    // Move: يمرر القيمة مباشرة (تُنقل الملكية)
                    let local_id = self.next_local_id;
                    self.next_local_id += 1;
                    self.define_var(capture.name.clone(), local_id);

                    let capture_type = self.intern_type(actual_type);
                    closure_mir.add_local(
                        capture_type,
                        Mutability::Immutable,
                        Some(capture.name.clone()),
                    );

                    println!(
                        "  [Closure Capture] متغير مُلتقط '{}' (local_id={}, mode={:?}) كقيمة في closure",
                        capture.name, local_id, capture.mode
                    );
                }
            }
        }

        // إدراج تعليمات إلغاء المرجع في بداية دالة closure
        for (ptr_local_id, val_local_id, mode) in &deref_instrs {
            if let Some(block) = closure_mir.blocks.get_mut(entry) {
                block.instructions.insert(
                    0,
                    Instruction::Assign(
                        Place::local_only(*val_local_id),
                        Rvalue::Dereference(
                            closure_mir.locals[*val_local_id].ty,
                            Place::local_only(*ptr_local_id),
                        ),
                    ),
                );
            }
            println!(
                "  [Closure Deref] إلغاء المرجع: *ptr_{} -> val_{} (mode={:?})",
                ptr_local_id, val_local_id, mode
            );
        }

        // Add parameters as locals in the closure function
        for param in &closure.parameters {
            let local_id = self.next_local_id;
            self.next_local_id += 1;
            self.define_var(param.name.value.clone(), local_id);

            // Resolve the declared parameter type (default to Number when omitted).
            let param_raw_type = if let Some(ty_id) = &param.param_type {
                self.resolve_type_identifier(ty_id)
            } else {
                ShahinType::Number
            };
            let param_type = self.intern_type(
                self.specialize_type(param_raw_type, &std::collections::HashMap::new()),
            );
            closure_mir.add_local(param_type, Mutability::Immutable, Some(param.name.value.clone()));
        }

        // Lower the closure body
        let (return_value, end_block) =
            self.lower_block_statement(&closure.body, &mut closure_mir, entry);

        // A closure body yields a value only when its last statement is a
        // trailing expression or an `ارجع` with a value. A body that ends in a
        // declaration (or any other statement) stays Void, even though
        // `lower_block_statement` reports a synthetic 0 for it.
        let body_ends_in_expression = match &closure.body {
            BlockStatement { statements, .. } => statements
                .last()
                .map(|s| {
                    s.as_any()
                        .downcast_ref::<ExpressionStatement>()
                        .is_some()
                })
                .unwrap_or(false),
            _ => true,
        };

        // If the last block doesn't have a proper return, add one with the return value
        if let Some(b) = closure_mir.blocks.get(end_block) {
            match &b.terminator {
                Terminator::Unreachable => {
                    // No return was generated, use the return value from the last expression
                    if let Some(b) = closure_mir.blocks.get_mut(end_block) {
                        if body_ends_in_expression {
                            b.terminator = Terminator::Return {
                                value: Some(return_value),
                            };
                        } else {
                            b.terminator = Terminator::Return { value: None };
                        }
                    }
                }
                _ => {
                    // Check if return value is None and update it
                    // This handles cases where return was already set but with None
                }
            }
        }

        // M1-ABI-AUTHORITY / A.2: a closure's canonical return type is the type
        // of the value its body actually yields, and Void when it yields
        // nothing. Without this, closure definitions carried no canonical
        // return type and mir_to_ir refused to emit them.
        let closure_return_tid = match closure_mir.blocks.get(end_block) {
            Some(b) => match &b.terminator {
                Terminator::Return { value: Some(op) } => Some(match op {
                    Operand::Copy(t, _) | Operand::Move(t, _) | Operand::Constant(t, _) => *t,
                }),
                _ => None,
            },
            None => None,
        };
        closure_mir.return_type = Some(match closure_return_tid {
            Some(tid) => tid,
            None => self.intern_type(ShahinType::Void),
        });

        // التحقق من الـ captures عبر تحليل MIR
        {
            let captures = closure.captures.borrow();
            let expected: Vec<CaptureInfo> = captures
                .iter()
                .enumerate()
                .map(|(i, cap)| CaptureInfo {
                    local_id: i,
                    mode: cap.mode,
                    captured_place: Place::local_only(i),
                    is_used: true,
                })
                .collect();
            if !expected.is_empty() {
                let mut mir_analyzer = ClosureCaptureAnalyzer::new();
                for cap in &expected {
                    mir_analyzer.add_outer_var(cap.local_id);
                }
                let mismatches = mir_analyzer.analyze_mir(&closure_mir, &expected);
                if !mismatches.is_empty() {
                    for msg in &mismatches {
                        println!("  [MIR Capture Verification] {}", msg);
                    }
                } else {
                    println!(
                        "  [MIR Capture Verification] ✓ الـ captures متطابقة مع الـ MIR ({} متغير)",
                        expected.len()
                    );
                }
            }
        }

        // Add the closure function to our list
        self.closure_functions.push(closure_mir);

        // Restore state for nested closure support
        self.var_map_stack = saved_var_map_stack;
        self.scope_locals = saved_scope_locals;
        self.scope_dropped = saved_scope_dropped;
        self.loop_scope_base = saved_loop_scope_base;
        self.next_local_id = saved_next_local_id;
        self.moved_locals = saved_moved_locals;
        self.definitely_moved_locals = saved_definitely_moved_locals;
        self.move_data = saved_move_data;

        // Return a constant operand with the closure name
        // The name will be resolved to a function pointer in IR generation
        // For now, we return a special marker that will be recognized
        (
            Operand::Constant(self.semantic.number_type(), Constant::String(closure_name)),
            block,
        )
    }

    fn lower_array_literal(
        &mut self,
        array_expr: &ArrayLiteral,
        mir: &mut MirFunction,
        block: BlockId,
        target: Option<Place>,
    ) -> (Operand, BlockId) {
        let mut current_block = block;

        // F6 (`AO-CORPUS-TRIAGE-01`): array LITERALS are not semantically complete yet.
        // Two representations exist and they do not compose:
        //   * the stdlib `مصفوفة` view -- an opaque runtime handle built by
        //     `مصفوفة_جديدة` / `مصفوفة_عين` (extern, `i8*`);
        //   * the literal view -- an aggregate the binding infers a type for.
        // The earlier lowering emitted per-element field stores into a bare `i8*`
        // slot, which produced INVALID LLVM IR (`invalid getelementptr indices`), and
        // building the literal with the runtime calls instead still leaves two type
        // identities for one array (the binding's inferred type vs the literal's) so
        // the value ends up with two destruction sites -> `STATUS_HEAP_CORRUPTION`.
        // Neither shape may ship, so the feature FAILS CLOSED with an actionable
        // message until the array representation is unified.

        let elem_type_id = if let Some(first) = array_expr.elements.first() {
            self.infer_type_from_expression(first.as_ref(), mir)
        } else {
            self.semantic.number_type()
        };
        let elem_type = self.type_of(elem_type_id).unwrap_or(ShahinType::Number);
        let type_id = self.intern_type(ShahinType::Array(Box::new(elem_type), None));

        // F6: when the caller offers the BINDING's own place, build the array straight
        // into it. Otherwise the literal produced a fresh temporary and the binding
        // `س = Copy(temp)` left TWO owners of the same runtime handle, so both drop
        // sites freed it (double free -> STATUS_HEAP_CORRUPTION 0xc0000374).
        // The binding's declared type and the literal's interned type are not the
        // same TypeId even when both are arrays (the binding infers from the
        // expression, the literal interns its own `Array(elem, None)`), so compare
        // the SHAPE instead of the id. A type-id comparison silently rejected the
        // target here, produced a temporary anyway, and left two owners of one
        // runtime handle -> double free.
        // The caller only offers a target when it knows it is binding THIS literal
        // (`lower_variable`'s ArrayLiteral arm), so a simple place is by construction
        // the right slot -- an array type-id lookup here is both unnecessary and
        // fragile (two TypeIds can denote the same array type, and a lookup failure
        // silently produced a second local, i.e. two owners of one runtime handle).
        let place = match target {
            Some(place) if place.is_simple() => place,
            _ => {
                let local_id = self.next_local_id;
                self.next_local_id += 1;
                mir.add_local(type_id, Mutability::Mutable, None);
                Place::local_only(local_id)
            }
        };
        let local_id = place.local();

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::StorageLive(local_id));
        }

        // F6 (`AO-CORPUS-TRIAGE-01`): an array value is a runtime `i8*` (see the
        // stdlib `مصفوفة` module: `مصفوفة_جديدة` / `مصفوفة_عين` are `extern` calls
        // over an opaque handle). Building the literal with per-ELEMENT FIELD STORES
        // assumed an aggregate `[N x T]` slot, so codegen emitted
        // `getelementptr i8*, i8** %local, i32 0, i32 <i>` -- INVALID IR: the pointee
        // `i8*` is not an aggregate. Every program with an array literal therefore
        // failed in `llc` (`invalid getelementptr indices`) and could not produce an
        // executable, even though the MIR looked well-formed.
        //
        // The literal is now built with the SAME runtime idiom the stdlib uses:
        // `arr = shahin_array_new(N)` followed by one `shahin_array_set(arr, i, e)`
        // per element, each as a MIR `Call` terminator over its own continuation
        // block (the same shape `lower_index_expression` and `lower_print_statement`
        // already use).
        let number_type = self.semantic.number_type();
        let len_local = mir.add_block();
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Call {
                func: Operand::Constant(
                    number_type,
                    Constant::String("shahin_array_new".to_string()),
                ),
                args: vec![Operand::Constant(
                    number_type,
                    Constant::Int(array_expr.elements.len() as i64),
                )],
                destination: Some((place.clone(), len_local)),
                target: len_local,
                unwind: len_local,
                return_type: Some(type_id),
            };
        }
        current_block = len_local;

        for (i, element) in array_expr.elements.iter().enumerate() {
            let (op, new_block) = self.lower_expression(element.as_ref(), mir, current_block);
            current_block = new_block;
            let after_set = mir.add_block();
            // B4 (Option B / #21, SRP-01-INDEXED-STORE-OPTION-B-CONTRACT-01 §4.2):
            // record the literal-init element store as a `Set` fact, mirroring the
            // inspected `array[i]=value` branch, so the ownership gate checks it
            // (constant index `i` within the `shahin_array_new` length) instead of
            // leaving an applicable candidate with no evidence. Additive evidence
            // only: no gate rule, verdict logic, or MIR schema change.
            mir.element_store_facts
                .push(crate::mir::MirElementStoreFact {
                    array_place: Some(place.clone()),
                    mutation: crate::mir::MirElementMutation::Set(Operand::Constant(
                        number_type,
                        Constant::Int(i as i64),
                    )),
                    block: current_block,
                });
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::Call {
                    func: Operand::Constant(
                        number_type,
                        Constant::String("shahin_array_set".to_string()),
                    ),
                    args: vec![
                        Operand::Copy(type_id, place.clone()),
                        Operand::Constant(number_type, Constant::Int(i as i64)),
                        op,
                    ],
                    destination: None,
                    target: after_set,
                    unwind: after_set,
                    return_type: None,
                };
            }
            current_block = after_set;
        }

        (Operand::Copy(type_id, place), current_block)
    }

    fn lower_index_expression(
        &mut self,
        index_expr: &IndexExpression,
        mir: &mut MirFunction,
        block: BlockId,
        target_place: Option<Place>,
    ) -> (Operand, BlockId) {
        let (left_op, b1) = self.lower_expression(index_expr.left.as_ref(), mir, block);
        let (idx_op, b2) = self.lower_expression(index_expr.index.as_ref(), mir, b1);

        // E0.2.1: Typed array element access via shahin_array_get
        let left_tid = crate::mir::operand_type_id(&left_op);
        let left_shahin = self.semantic.type_id_to_shahin_type(left_tid);

        let elem_type_id = match &left_shahin {
            ShahinType::Array(inner, _) => self.semantic.shahin_type_to_type_id(inner),
            _ => left_tid,
        };

        // F6-a (`AO-CORPUS-TRIAGE-01`): the array operand is passed to
        // `shahin_array_get` AS IT IS.
        //
        // It used to be copied into a fresh Array-typed local first ("store array in a
        // local"). For an owning type that local is a SECOND OWNER of the same runtime
        // handle: `insert_automatic_drops` gives every drop-owning local its own
        // destructor, so `م[0]` freed the handle once for the temporary and once for
        // `م` -- STATUS_HEAP_CORRUPTION (0xc0000374) at teardown, while the ownership
        // gate reported Accept because each LOCAL was destroyed exactly once. The
        // mechanism was found by dumping the shipping MIR (`--dump-before`):
        //
        //   block 4: Assign(Local{1}, Use(Array, Copy(Local{0})))   <- the extra owner
        //            Call shahin_array_get(Copy(Local{1}), 0) -> Local{2}
        //
        // `Terminator::Call::args` takes `Operand`s, so the temporary was not needed at
        // all: `left_op` is already exactly what the argument has to be.

        // Call shahin_array_get(array, index) -> elem_type
        //
        // When the caller named a destination, the accessor writes straight into
        // that slot. The result is a fresh duplicate that only this binding
        // consumes, so a compiler temporary here would be a SECOND owner of one
        // allocation: both the temp and the binding get a destructor and the
        // value is released twice (the same defect D3-A fixed for call results).
        let (elem_place, elem_type_id, make_temp) = match target_place {
            Some(place) => (place, elem_type_id, false),
            None => {
                let elem_local_id = self.next_local_id;
                self.next_local_id += 1;
                mir.add_local(elem_type_id, Mutability::Immutable, None);
                (Place::local_only(elem_local_id), elem_type_id, true)
            }
        };
        let get_func = Operand::Constant(
            self.semantic.number_type(),
            Constant::String("shahin_array_get".to_string()),
        );
        let next_block = mir.add_block();
        if let Some(b) = mir.blocks.get_mut(b2) {
            if make_temp {
                b.push_instruction(Instruction::StorageLive(elem_place.local()));
            }
            b.terminator = Terminator::Call {
                func: get_func,
                args: vec![left_op, idx_op],
                destination: Some((elem_place.clone(), next_block)),
                target: next_block,
                unwind: next_block,
                return_type: Some(elem_type_id),
            };
        }

        (Operand::Copy(elem_type_id, elem_place), next_block)
    }

    fn lower_struct_literal(
        &mut self,
        struct_expr: &StructLiteral,
        mir: &mut MirFunction,
        block: BlockId,
        target_place: Option<Place>,
    ) -> (Operand, BlockId) {
        let mut current_block = block;

        // Get the struct type from the semantic information
        let struct_type_name = struct_expr.struct_type.value.clone();

        // Track the specialized struct name for use in StructConstruct
        let mut specialized_struct_name = struct_type_name.clone();

        // Use the target place if provided, otherwise create a new local
        let place = if let Some(p) = target_place {
            p
        } else {
            // Create a new local for the struct
            let local_id = self.next_local_id;
            self.next_local_id += 1;

            // Strategy 1: Try to look up in instantiated_struct_types (populated by semantic analysis)
            // This contains properly substituted types like "زوج<عدد, نص>"
            let normalized_orig = struct_type_name.replace('\u{0647}', "\u{0629}");

            // Try direct lookup first
            let type_id =
                if let Some(instantiated) = self.instantiated_struct_types.get(&normalized_orig) {
                    // Extract the type from instantiated_struct_types
                    match instantiated {
                        ShahinType::Struct(name, fields) => {
                            let norm_name = name.replace('\u{0647}', "\u{0629}");
                            specialized_struct_name = norm_name.clone();
                            if let Some(existing_id) = self.lookup_by_name(&norm_name) {
                                existing_id
                            } else {
                                // Create new with substituted fields
                                self.intern_type(ShahinType::Struct(norm_name, fields.clone()))
                            }
                        }
                        _ => {
                            specialized_struct_name = normalized_orig.clone();
                            self.intern_type(instantiated.clone())
                        }
                    }
                } else {
                    // Strategy 2a: Try direct arena lookup for concrete (non-generic) structs.
                    // Nested literals (e.g. "موقع {...}" inside a function returning "نطاق")
                    // must NOT inherit the enclosing function's return type.
                    let direct = self.lookup_by_name(&normalized_orig).filter(|id| {
                        self.struct_fields(*id).map_or(false, |fields| {
                            !fields
                                .iter()
                                .any(|(_, t)| matches!(t, ShahinType::TypeVar(_)))
                        })
                    });
                    if let Some(existing_id) = direct {
                        specialized_struct_name = normalized_orig.clone();
                        existing_id
                    }
                    // Strategy 2b: fall back to the current function's return type
                    // This works when we're returning a generic struct from a generic function
                    // Get function name from current_function
                    else if let Some(ref func) = self.current_function {
                        if let Some(ref func_name) = func.name {
                            if let Some(ret_type) = self.function_return_types.get(func_name) {
                                // Use the return type if it's a struct
                                match ret_type {
                                    ShahinType::Struct(name, fields) => {
                                        let norm_name = name.replace('\u{0647}', "\u{0629}");
                                        specialized_struct_name = norm_name.clone();
                                        if let Some(existing_id) = self.lookup_by_name(&norm_name) {
                                            existing_id
                                        } else {
                                            self.intern_type(ShahinType::Struct(
                                                norm_name,
                                                fields.clone(),
                                            ))
                                        }
                                    }
                                    _ => {
                                        // Fallback: create new type with empty fields
                                        self.intern_type(ShahinType::Struct(
                                            normalized_orig,
                                            Vec::new(),
                                        ))
                                    }
                                }
                            } else {
                                // Fallback
                                self.intern_type(ShahinType::Struct(normalized_orig, Vec::new()))
                            }
                        } else {
                            // Fallback
                            self.intern_type(ShahinType::Struct(normalized_orig, Vec::new()))
                        }
                    } else {
                        // Fallback
                        self.intern_type(ShahinType::Struct(normalized_orig, Vec::new()))
                    }
                };
            mir.add_local(type_id, Mutability::Mutable, None);
            Place::local_only(local_id)
        };

        // Lower field values through the consuming door (option 3): a
        // struct-literal field value is a transfer host, so a fact-carrying
        // place (identifier or projected `obj.field`) and a fresh intrinsic
        // array result must be served by a
        // carrier move record and returned as `Operand::Move`, exactly like the
        // Bind/Assign/Return hosts. The authority already records a
        // `StructField` move fact for each field value (the StructLiteral arm in
        // `semantic_arena.rs`); the drop schedule (`MoveData` over
        // `StructConstruct` operands, `move_tracking.rs`) and the gate operand
        // scan already understand the resulting `Move`. Copy-typed values carry
        // no fact and fall through unchanged (fail-closed).
        let mut field_values: Vec<(String, Operand)> = Vec::new();
        let first_field_move_record = mir.move_records.len();
        // `AO-LEGACY-OPTION-CTOR-IFLET-01` (struct-field host): a field whose
        // declared type is a builtin Option/Result names that instance exactly,
        // the same way an assignment destination does. Publish it for the
        // duration of the field value so `بعض`/`لا_شيء`/`نجاح`/`فشل` resolve
        // instead of failing closed with only the payload in hand. The hint is
        // inert for every other field type: both constructor lowerers filter it
        // through `builtin_enum_instance_name_of`.
        let declared_field_types: Vec<(String, ShahinType)> = mir
            .locals
            .get(place.local())
            .map(|decl| decl.ty)
            .and_then(|ty| {
                self.struct_fields(ty).or_else(|| match self.type_of(ty) {
                    Some(ShahinType::Struct(_, fields)) => Some(fields),
                    _ => None,
                })
            })
            .unwrap_or_default();
        // #29-B: floor for temporaries created by this literal's fields.
        let first_field_temp_floor = self.next_local_id;
        let mut field_literal_spans: Vec<Option<crate::source_manager::SourceSpan>> = Vec::new();
        for field in &struct_expr.fields {
            let first_field_temp = self.next_local_id;
            let declared_field_type = declared_field_types
                .iter()
                .find(|(name, _)| {
                    name == &field.name.value
                        || name.replace('\u{0647}', "\u{0629}")
                            == field.name.value.replace('\u{0647}', "\u{0629}")
                })
                .map(|(_, ty)| ty.clone());
            let saved_assign_hint = self.assign_type_hint.take();
            self.assign_type_hint = declared_field_type;
            let (field_op, new_block) =
                self.lower_consuming_expression(field.value.as_ref(), mir, current_block, false);
            self.assign_type_hint = saved_assign_hint;
            current_block = new_block;
            // The constructed aggregate owns each field value: the backend
            // loads the materialisation temporary's handle into the field and
            // nulls the temporary slot. Retire the temporary's scope-exit drop,
            // which would otherwise release the field's allocation a second
            // time (measured: false DBLFREE-RELEASE-R1 on a struct parameter
            // field copied into a literal and then overwritten).
            self.consume_anonymous_owned_temp(&field_op, place.local(), first_field_temp, mir);
            field_literal_spans.push(
                field
                    .value
                    .as_any()
                    .downcast_ref::<StructLiteral>()
                    .map(|literal| literal.span.clone()),
            );
            field_values.push((field.name.value.clone(), field_op));
        }

        // Nested/runtime field expressions can advance the CFG after their
        // source temporary is produced. The move is executed by the eventual
        // StructConstruct, so anchor each field transfer at that consumer
        // instruction (the carrier location audited by OGA-UAM/OGA-MOVE).
        let consumer_location = Location {
            block: current_block,
            statement: mir
                .blocks
                .get(current_block)
                .map(|b| b.instructions.len())
                .unwrap_or(0),
        };
        for (_, operand) in &field_values {
            if let Operand::Move(_, moved_place) = operand {
                for record in &mut mir.move_records[first_field_move_record..] {
                    if record.place == *moved_place {
                        record.location = consumer_location;
                    }
                }
            }
        }

        // #29-B (OGA-DROP-MISSING-DROP): a nested struct literal's temporary is
        // consumed by this aggregate (its handle is loaded into the field and
        // its slot nulled), so `consume_anonymous_owned_temp` retires its drop.
        // The authority reads MOVE RECORDS, so the transfer must be recorded and
        // served by an explicit `Move` — anchored to the fact the semantic door
        // mints for this literal's own span (never fabricated).
        for (idx, (_, operand)) in field_values.iter_mut().enumerate() {
            let Operand::Copy(ty, src_place) = operand else {
                continue;
            };
            let src_local = src_place.local();
            let anonymous_consumed = src_place.projection().is_empty()
                && src_local >= first_field_temp_floor
                && src_local < mir.locals.len()
                && mir.locals[src_local].name.is_none()
                && self.definitely_moved_locals.contains(&src_local)
                && self
                    .type_of(*ty)
                    .is_some_and(|shahin_ty| self.type_needs_drop(&shahin_ty));
            if !anonymous_consumed {
                continue;
            }
            let ty = *ty;
            let place = src_place.clone();
            let fact = field_literal_spans
                .get(idx)
                .and_then(|span| span.as_ref())
                .and_then(|span| self.semantic.move_fact_for_span(span));
            if fact.is_none() {
                // No anchored evidence: keep the previous fail-closed shape.
                continue;
            }
            mir.add_move_record(MirMoveRecord {
                ty,
                place: place.clone(),
                location: consumer_location,
                terminal: false,
                fact,
            });
            *operand = Operand::Move(ty, place);
        }

        // #29-B (OGA-DROP-MISSING-DROP): when a nested struct literal's
        // temporary is consumed by this aggregate, the drop sweep skips its
        // scope-exit drop (`consume_anonymous_owned_temp`) because the field
        // load takes the handle. The gate reads MOVE RECORDS, not that internal
        // set, so the transfer must be recorded too — otherwise the temporary
        // is "dropped nowhere and moved nowhere" (measured on `م[0].موقع.
        // مدينة.اسم`, local 3). No fact is fabricated: the record mirrors the
        // carrier's own consumption of the temporary.

        let result_ty = if place.local() < mir.locals.len() {
            mir.locals[place.local()].ty
        } else {
            self.semantic.number_type()
        };

        // Generate struct construction using the new Rvalue::StructConstruct
        // Use the specialized struct name for correct IR generation
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct {
                    result_ty,
                    struct_type: specialized_struct_name,
                    fields: field_values,
                },
            ));
        }
        (Operand::Copy(result_ty, place), current_block)
    }

    /// Get the type of a field from a struct definition
    fn get_field_type_from_expr(
        &self,
        expr: &dyn Expression,
        field_name: &str,
        mir: &MirFunction,
    ) -> ShahinType {
        let any = expr.as_any();

        // Explicit dereference `*ptr`: resolve the field on the pointed-to type
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.get_field_type_from_expr(prefix.right.as_ref(), field_name, mir);
            }
        }

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            // Look up the variable
            if let Some(local_id) = self.lookup_var(&ident.value) {
                if local_id < mir.locals.len() {
                    let local = &mir.locals[local_id];
                    if let Some(mut ty) = self.type_of(local.ty) {
                        // Auto-dereference
                        loop {
                            match ty {
                                ShahinType::Ref(inner, _) => ty = *inner,
                                ShahinType::Pointer(inner) => ty = *inner,
                                _ => break,
                            }
                        }

                        // Handle Struct type
                        if let ShahinType::Struct(_struct_name, fields) = &ty {
                            for (name, field_ty) in fields {
                                if name == field_name {
                                    return field_ty.clone();
                                }
                            }
                            // Field not found in struct, return Number as fallback
                        }

                        // Handle Generic type (e.g., حاوية<ت>)
                        if let ShahinType::Generic(struct_name, type_args) = ty {
                            // First, try to find instantiated struct type (e.g., حاوية_عدد)
                            for (_inst_name, inst_ty) in &self.instantiated_struct_types {
                                if let ShahinType::Generic(inst_gen_name, inst_args) = inst_ty {
                                    if *inst_gen_name == *struct_name && *inst_args == *type_args {
                                        // Found instantiated type! Use it directly
                                        if let ShahinType::Struct(_, fields) = inst_ty {
                                            for (name, field_ty) in fields {
                                                if name == field_name {
                                                    return field_ty.clone();
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // Fallback: Look up the generic struct definition and substitute
                            if let Some(type_id) = self.lookup_by_name(&struct_name) {
                                if let Some(ShahinType::Struct(_, fields)) = self.type_of(type_id) {
                                    // Find the field and return its type
                                    for (name, field_ty) in fields {
                                        if name == field_name {
                                            // If the field is a TypeVar, we need to substitute it
                                            if let ShahinType::TypeVar(idx) = field_ty {
                                                // Substitute with the corresponding type arg
                                                if idx < type_args.len() {
                                                    return type_args[idx].clone();
                                                }
                                            }
                                            return field_ty.clone();
                                        }
                                    }
                                }
                            }
                            // Couldn't find struct definition
                        }
                    }
                }
            }
            // Special handling for '???'/'???' (self)
            if ident.value == "\u{0630}\u{0627}\u{062A}"
                || ident.value == "\u{0647}\u{0630}\u{0627}"
            {
                if let Some(local_id) = self.lookup_var("\u{0630}\u{0627}\u{062A}") {
                    if local_id < mir.locals.len() {
                        let local = &mir.locals[local_id];
                        // E3.2-A: type_of() reads SA first, then TC fallback.
                        // Keep types() as well since TC shadow indices match for primitives.
                        if let Some(ty_owned) = self.type_of(local.ty) {
                            let mut ty = &ty_owned;
                            while let ShahinType::Ref(inner, _) = ty {
                                ty = inner;
                            }
                            while let ShahinType::Pointer(inner) = ty {
                                ty = inner;
                            }

                            // First try: check if this is a directly instantiated struct
                            if let ShahinType::Struct(_, fields) = ty {
                                for (name, field_ty) in fields {
                                    if name == field_name {
                                        return field_ty.clone();
                                    }
                                }
                            }

                            // Second try: check instantiated_struct_types for generic self
                            if let ShahinType::Generic(struct_name, type_args) = ty {
                                // Try to find in instantiated_struct_types
                                for (_inst_name, inst_ty) in &self.instantiated_struct_types {
                                    if let ShahinType::Generic(inst_gen_name, inst_args) = inst_ty {
                                        if *inst_gen_name == *struct_name
                                            && *inst_args == *type_args
                                        {
                                            if let ShahinType::Struct(_, fields) = inst_ty {
                                                for (name, field_ty) in fields {
                                                    if name == field_name {
                                                        return field_ty.clone();
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Fallback: Look up base struct and substitute TypeVars
                                if let Some(type_id) = self.lookup_by_name(struct_name) {
                                    if let Some(ShahinType::Struct(_, fields)) =
                                        self.type_of(type_id)
                                    {
                                        for (name, field_ty) in fields {
                                            if name == field_name {
                                                // Substitute TypeVar with type arg
                                                if let ShahinType::TypeVar(idx) = field_ty {
                                                    if idx < type_args.len() {
                                                        return type_args[idx].clone();
                                                    }
                                                }
                                                return field_ty.clone();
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

        // Default to Number if we can't determine
        ShahinType::Number
    }

    /// CONTRACT-133 (#133, decisions D-6/D-8): record — as a FACT — that a
    /// store through a reference is about to be lowered. The verdict belongs to
    /// `OwnershipForward`; lowering must not issue one (this route used to issue
    /// none at all, and the arena route issued one of its own, so the same
    /// program had two different answers).
    fn record_deref_store_fact(
        &mut self,
        ptr_expr: &dyn Expression,
        mir: &MirFunction,
        block: BlockId,
    ) {
        let Some((ptr_place, ptr_ty)) = self.resolve_lvalue_place(ptr_expr, mir) else {
            return;
        };
        let Some(kind) = self.semantic.types.get(ptr_ty.0) else {
            return;
        };
        let (referent_ty, is_mut, is_raw_pointer) = match kind {
            crate::semantic_arena::ArenaTypeKind::Ref(inner, mutable) => (*inner, *mutable, false),
            crate::semantic_arena::ArenaTypeKind::Pointer(inner) => (*inner, false, true),
            _ => return,
        };
        let statement = mir
            .blocks
            .get(block)
            .map(|b| b.instructions.len())
            .unwrap_or(0);
        self.deref_store_facts.push(crate::mir::MirDerefStoreFact {
            ptr_place,
            referent_ty,
            is_mut,
            is_raw_pointer,
            location: Location { block, statement },
        });
    }

    /// AO-LEGACY-REF-FIELD-STORE-NO-FACT-01 (CONTRACT-133 pattern, mirroring
    /// `arena_to_mir`'s `reference_info`): a projected store whose base local
    /// is a reference/pointer is a store THROUGH that reference — the emitter
    /// loads the pointer out of the base slot and walks the field chain on the
    /// pointee. Record the same `MirDerefStoreFact` the arena route records;
    /// the mutability verdict belongs to `OwnershipForward`
    /// (`OGA-DEREF-STORE-SHARED-REF`), never to lowering.
    fn record_projected_ref_store_fact(
        &mut self,
        place: &Place,
        mir: &MirFunction,
        block: BlockId,
    ) {
        let base_local = place.local();
        let Some(ty) = mir.locals.get(base_local).map(|local| local.ty) else {
            return;
        };
        let Some(kind) = self.semantic.types.get(ty.0) else {
            return;
        };
        let (referent_ty, is_mut, is_raw_pointer) = match kind {
            crate::semantic_arena::ArenaTypeKind::Ref(inner, mutable) => (*inner, *mutable, false),
            crate::semantic_arena::ArenaTypeKind::Pointer(inner) => (*inner, false, true),
            _ => return,
        };
        let statement = mir
            .blocks
            .get(block)
            .map(|b| b.instructions.len())
            .unwrap_or(0);
        self.deref_store_facts.push(crate::mir::MirDerefStoreFact {
            ptr_place: Place::local_only(base_local),
            referent_ty,
            is_mut,
            is_raw_pointer,
            location: Location { block, statement },
        });
    }

    /// Resolve a pure lvalue expression (`ident` or a `a.b.c` field chain) to
    /// the MIR place it names, WITHOUT emitting any read. Used by the
    /// assignment lowering, which must store into the named place rather than
    /// into a temporary copy of it. Only struct values (not references) are
    /// walked: an implicit deref would need a `Deref` projection in front of
    /// the field path, which this helper deliberately does not guess.
    fn resolve_lvalue_place(
        &mut self,
        expr: &dyn Expression,
        mir: &MirFunction,
    ) -> Option<(Place, TypeId)> {
        let any = expr.as_any();
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let local = self.lookup_var(&ident.value)?;
            let ty = mir.locals.get(local)?.ty;
            return Some((Place::local_only(local), ty));
        }
        // An explicit dereference names the pointee, whose address the emitter
        // already computes from the reference/pointer local. Resolving to the
        // inner place (no extra `Deref` projection) therefore lands on the
        // same storage, and a field path above it (`(*ر).اسم`) can be stored.
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.resolve_lvalue_place(prefix.right.as_ref(), mir);
            }
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return self.resolve_lvalue_place(deref.expression.as_ref(), mir);
        }
        let field_access = any.downcast_ref::<FieldAccess>()?;
        let (mut place, object_ty) =
            self.resolve_lvalue_place(field_access.object.as_ref(), mir)?;
        let mut object_shahin = self.type_of(object_ty)?;
        // A reference/pointer base names the pointee's memory. The emitter
        // loads the pointer out of the base slot and walks the field chain on
        // the pointee (`emit_field_address`'s pointer-backed path), so unwrap
        // here for field lookup without adding a Deref projection.
        while let ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) = object_shahin {
            object_shahin = *inner;
        }
        let ShahinType::Struct(_, fields) = &object_shahin else {
            return None;
        };
        let field_name = &field_access.field.value;
        let field_idx = fields
            .iter()
            .position(|(n, _)| n == field_name)
            .or_else(|| {
                fields
                    .iter()
                    .position(|(n, _)| n == &field_name.replace('\u{0647}', "\u{0629}"))
            })?;
        let field_ty = self.intern_type(fields[field_idx].1.clone());
        match &mut place {
            Place::Local { projection, .. } => projection.push(Projection::Field(field_idx as u32)),
        }
        Some((place, field_ty))
    }

    /// Store `rhs` into an owned projected field place. A field store is a
    /// canonical transfer host: the Path B materializer records an `Assign`
    /// move fact for it (`is_field || is_bound`), so the RHS must be lowered
    /// through the fact-gated consuming path, exactly like a bound assignment;
    /// a plain `lower_expression` read leaves the RHS a `Copy` with no carrier
    /// record (a false Reject on a legal field-store program). The aggregate
    /// owns the value afterwards, so the RHS materialisation temporary must be
    /// retired (codegen nulls the slot when it hands the handle over), the
    /// field's previous value must be released first, and the store must not
    /// disturb the Move record anchored at the insertion point.
    fn lower_projected_field_store(
        &mut self,
        dest_place: Place,
        field_ty: TypeId,
        rhs: &dyn Expression,
        mir: &mut MirFunction,
        block: BlockId,
        origin: Option<ProjectedStoreOrigin>,
    ) -> (Operand, BlockId) {
        let base_local = dest_place.local();
        let field_needs_drop = self
            .type_of(field_ty)
            .map(|ty| self.type_needs_drop(&ty))
            .unwrap_or(false);
        let first_rhs_temp = self.next_local_id;
        let rhs_move_record_start = mir.move_records.len();
        let (right_op, b2) = self.lower_consuming_expression(rhs, mir, block, false);
        if let Operand::Move(_, src_place) = &right_op {
            if src_place.is_simple() {
                self.moved_locals.insert(src_place.local());
                self.definitely_moved_locals.insert(src_place.local());
            }
        } else if let Operand::Copy(_, src_place) = &right_op {
            if src_place.is_simple()
                && src_place.local() < mir.locals.len()
                && mir.locals[src_place.local()].name.is_some()
            {
                if self
                    .type_of(mir.locals[src_place.local()].ty)
                    .map_or(false, |ty| self.type_needs_drop(&ty))
                {
                    self.moved_locals.insert(src_place.local());
                    self.definitely_moved_locals.insert(src_place.local());
                }
            }
        }
        self.consume_anonymous_owned_temp(&right_op, base_local, first_rhs_temp, mir);
        // Overwriting an owned field releases the previous value first;
        // otherwise the old allocation leaks. A zero-initialised (null) field
        // makes the release a no-op, and the RHS is materialised before the
        // Drop, so a self-assignment cannot read freed memory.
        //
        // The inserted `Drop` shifts the store one statement later, so a `Move`
        // record anchored at the current insertion point must follow it or the
        // Gate reports a false Move / orphan record pair (measured on a field
        // array literal).
        if field_needs_drop {
            if let Operand::Move(_, moved_place) = &right_op {
                let insert_at = mir
                    .blocks
                    .get(b2)
                    .map(|b| b.instructions.len())
                    .unwrap_or(0);
                if let Some(record) = mir.move_records[rhs_move_record_start..]
                    .iter_mut()
                    .rev()
                    .find(|record| {
                        record.place == *moved_place
                            && record.location.block == b2
                            && record.location.statement == insert_at
                            && record.fact.is_some()
                    })
                {
                    record.location.statement += 1;
                }
            }
        }
        let field_path = dest_place.projection().to_vec();
        let store_base_local = Some(dest_place.local());
        if let Some(b) = mir.blocks.get_mut(b2) {
            if field_needs_drop {
                b.push_instruction(Instruction::Drop(
                    dest_place.clone(),
                    crate::mir::DROP_ID_UNASSIGNED,
                ));
            }
            b.push_instruction(Instruction::Assign(
                dest_place,
                Rvalue::Use(field_ty, right_op.clone()),
            ));
        }
        // SRP-01 Option A: preserve the element-handle provenance of the write
        // as a FACT. The store index is the last instruction just pushed; the
        // shadow reporter re-validates every link against this MIR, so a wrong
        // or missing link is reported, never assumed safe.
        if let Some(origin) = origin {
            let statement = mir
                .blocks
                .get(b2)
                .map(|b| b.instructions.len().saturating_sub(1))
                .unwrap_or(0);
            debug_assert_eq!(Some(origin.handle_local), store_base_local);
            mir.projected_field_store_facts
                .push(crate::mir::ProjectedFieldStoreFact {
                    producer_symbol: origin.producer_symbol.to_string(),
                    container: origin.container,
                    container_is_addressable: origin.container_is_addressable,
                    index: origin.index,
                    handle_local: origin.handle_local,
                    producer_block: origin.producer_block,
                    location: Location {
                        block: b2,
                        statement,
                    },
                    field_path,
                    chain_note: origin.chain_note,
                });
        }
        self.moved_locals.remove(&base_local);
        self.definitely_moved_locals.remove(&base_local);
        (right_op, b2)
    }

    /// Resolve a field's type from the already-lowered object operand. The
    /// operand's `TypeId` is exact even when the AST expression is itself a
    /// field access (`ن.الحالة.المدخل`): `get_field_type_from_expr` re-walks the
    /// AST and can only name an identifier's struct, so a nested read used to
    /// fall back to `Number` — the temp was then never dropped (the string
    /// leaked) and the ownership gate lost the field's string identity.
    fn field_type_from_operand(&self, object: &Operand, field_name: &str) -> Option<ShahinType> {
        let type_id = match object {
            Operand::Copy(ty, _) | Operand::Move(ty, _) | Operand::Constant(ty, _) => *ty,
        };
        let mut ty = self.type_of(type_id)?;
        loop {
            match ty {
                ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => ty = *inner,
                _ => break,
            }
        }
        self.lookup_field_in_type(&ty, field_name)
    }

    /// AO-STRUCT-LAYOUT-01: struct name carried by an already-lowered operand.
    ///
    /// `get_struct_name` re-walks the AST, which loses the name whenever the
    /// node has no resolvable type in the current scope — closure captures are
    /// the canonical case (the captured variable lives in the outer scope, so
    /// `lookup_var` misses and the name fell through to the literal
    /// `"Unknown"`, poisoning the layout authority downstream). The MIR operand
    /// is the authoritative shape, so read its TypeId first and only then the
    /// declared type of its local.
    fn struct_name_from_operand(&self, object: &Operand, mir: &MirFunction) -> Option<String> {
        let mut candidates = Vec::new();
        match object {
            Operand::Copy(t, _) | Operand::Move(t, _) | Operand::Constant(t, _) => {
                candidates.push(*t)
            }
        }
        if let Operand::Copy(_, place) | Operand::Move(_, place) = object {
            let local = place.local();
            if let Some(decl) = mir.locals.get(local) {
                candidates.push(decl.ty);
            }
        }
        for tid in candidates {
            if let Some(name) = self.struct_name_from_type_id(tid) {
                return Some(name);
            }
        }
        None
    }

    /// Unwrap `Ref`/`Pointer` layers off a TypeId's type and take the struct or
    /// generic name. `Unknown` is not a name, so it yields `None` rather than a
    /// placeholder that a downstream consumer would have to second-guess.
    fn struct_name_from_type_id(&self, type_id: TypeId) -> Option<String> {
        let mut ty = self.type_of(type_id)?;
        loop {
            match ty {
                ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => ty = *inner,
                _ => break,
            }
        }
        match &ty {
            ShahinType::Struct(name, _) if !name.is_empty() && name != "Unknown" => {
                Some(name.clone())
            }
            ShahinType::Generic(name, _) if !name.is_empty() && name != "Unknown" => {
                Some(name.clone())
            }
            _ => None,
        }
    }

    /// Field lookup on a concrete struct or an instantiated generic struct,
    /// substituting a `TypeVar` field with the matching type argument.
    fn lookup_field_in_type(&self, ty: &ShahinType, field_name: &str) -> Option<ShahinType> {
        match ty {
            ShahinType::Struct(_, fields) => fields
                .iter()
                .find(|(name, _)| name == field_name)
                .map(|(_, field_ty)| field_ty.clone()),
            ShahinType::Generic(struct_name, type_args) => {
                for (_inst_name, inst_ty) in &self.instantiated_struct_types {
                    if let ShahinType::Generic(inst_gen_name, inst_args) = inst_ty {
                        if inst_gen_name == struct_name && inst_args == type_args {
                            if let ShahinType::Struct(_, fields) = inst_ty {
                                if let Some((_, field_ty)) =
                                    fields.iter().find(|(name, _)| name == field_name)
                                {
                                    return Some(field_ty.clone());
                                }
                            }
                        }
                    }
                }
                let type_id = self.lookup_by_name(struct_name)?;
                let Some(ShahinType::Struct(_, fields)) = self.type_of(type_id) else {
                    return None;
                };
                let (_, field_ty) = fields.iter().find(|(name, _)| name == field_name)?;
                if let ShahinType::TypeVar(idx) = field_ty {
                    return type_args.get(*idx).cloned();
                }
                Some(field_ty.clone())
            }
            _ => None,
        }
    }

    fn lower_field_access(
        &mut self,
        field_expr: &FieldAccess,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Detect enum variant access: `EnumName::VariantName` parses as a
        // FieldAccess, but when the object is a bare enum type name (not a
        // variable) this is a unit enum variant — lower it to its discriminant
        // constant instead of a field access on the type name.
        if let Some(object_ident) = field_expr.object.as_any().downcast_ref::<Identifier>() {
            let enum_name = object_ident.value.clone();
            let var = self.lookup_var(&enum_name);
            if var.is_none() {
                // The semantic analyzer registers type names with `ة` (the AST
                // carries the lexer-normalized `ه` form), so try both forms.
                let type_id = self
                    .lookup_by_name(&enum_name)
                    .or_else(|| self.lookup_by_name(&enum_name.replace('\u{0647}', "\u{0629}")));
                if let Some(type_id) = type_id {
                    if let Some(ShahinType::Enum(_, variants)) = self.type_of(type_id) {
                        let variant_name = &field_expr.field.value;
                        for variant in variants.iter() {
                            if &variant.name == variant_name {
                                // Unit variant access: `EnumName::Variant`. The enum
                                // value must be the `{tag, data}` struct (same shape
                                // as lower_enum_constructor), NOT a bare i64 tag,
                                // otherwise storing it into an enum-typed field/return
                                // produces `store i64, {i64, i64}*` and corrupts memory.
                                let enum_local = self.next_local_id;
                                self.next_local_id += 1;
                                mir.add_local(type_id, Mutability::Immutable, None);
                                let enum_place = Place::local_only(enum_local);
                                if let Some(b) = mir.blocks.get_mut(block) {
                                    b.push_instruction(Instruction::Assign(
                                        enum_place.clone(),
                                        Rvalue::StructConstruct {
                                            result_ty: type_id,
                                            struct_type: format!("enum_{}", enum_name),
                                            fields: vec![
                                                (
                                                    "tag".to_string(),
                                                    Operand::Constant(
                                                        self.semantic.number_type(),
                                                        Constant::Int(variant.discriminant as i64),
                                                    ),
                                                ),
                                                (
                                                    "data".to_string(),
                                                    Operand::Constant(
                                                        self.semantic.number_type(),
                                                        Constant::Int(0),
                                                    ),
                                                ),
                                            ],
                                        },
                                    ));
                                }
                                return (Operand::Copy(type_id, enum_place), block);
                            }
                        }
                    }
                }
            }
        }

        // Lower the object expression first
        let (mut object_op, current_block) =
            self.lower_expression(field_expr.object.as_ref(), mir, block);

        // Un-move the struct object so it can be properly dropped at scope exit.
        // Field access should be a partial move, not a full-struct move.
        // We only keep the move for primitives (which don't need dropping).
        if let Operand::Move(_, p) = &object_op {
            let local_id = p.local();
            if local_id < mir.locals.len() && !self.needs_drop(local_id, mir) {
                // Primitive type, keep as move
            } else {
                // Non-primitive type, convert to copy to allow proper struct-level drop
                self.moved_locals.remove(&local_id);
                self.definitely_moved_locals.remove(&local_id);
                object_op = Operand::Copy(mir.locals[local_id].ty, p.clone());
            }
        }

        if let Operand::Copy(_, p) = &object_op {
            if self.definitely_moved_locals.contains(&p.local()) && self.needs_drop(p.local(), mir)
            {
                let local = p.local();
                let field = field_expr.field.value.clone();
                self.emit_use_after_move_during_lowering(
                    local,
                    mir,
                    &format!("قراءة الحقل '{}' من قيمة نُقلت سابقًا", field),
                );
            }
        }

        // Auto-dereference if the object is a reference. Materialise the
        // dereference into a fresh temp only when the pointee type is
        // cloneable (deep-copyable): Str, struct of cloneable leaves, array
        // of cloneable elements, or a primitive. For non-cloneable owned types
        // (enum, optional, builtin container) the backend cannot copy the
        // pointee, so we keep `object_op` as the reference/pointer and let
        // the FieldAccess rvalue address the field directly through it.
        while let Some(inner_ty) = self.get_reference_inner_type(&object_op, mir) {
            if !self.pointee_cloneable(&inner_ty) {
                break;
            }
            let deref_local = self.next_local_id;
            self.next_local_id += 1;
            let type_id = self.intern_type(inner_ty.clone());
            mir.add_local(type_id, Mutability::Immutable, None);
            let deref_place = Place::local_only(deref_local);
            if let Operand::Copy(_, p) | Operand::Move(_, p) = &object_op {
                let p = p.clone();
                if let Some(b) = mir.blocks.get_mut(current_block) {
                    b.push_instruction(Instruction::Assign(
                        deref_place.clone(),
                        Rvalue::Dereference(type_id, p),
                    ));
                }
                object_op = Operand::Copy(type_id, deref_place);
            } else {
                break;
            }
        }

        // Try to get the struct type from the object's type
        let struct_type = self
            .get_struct_name(field_expr.object.as_ref(), mir)
            .or_else(|| self.struct_name_from_operand(&object_op, mir))
            .unwrap_or_else(|| "Unknown".to_string());

        let field_name = field_expr.field.value.clone();

        // Get the actual field type from the struct definition. The lowered
        // object's TypeId is authoritative (it also covers nested reads); the
        // AST re-walk is the fallback for hand-built MIR shapes.
        let field_type = self
            .field_type_from_operand(&object_op, &field_name)
            .unwrap_or_else(|| {
                self.get_field_type_from_expr(field_expr.object.as_ref(), &field_name, mir)
            });
        let _field_needs_drop = self.type_needs_drop(&field_type);

        // Create a new local for the field access result
        let local_id = self.next_local_id;
        self.next_local_id += 1;
        let type_id = self.intern_type(field_type);
        mir.add_local(type_id, Mutability::Immutable, None);
        let place = Place::local_only(local_id);

        // Generate field access using the new Rvalue::FieldAccess
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::FieldAccess {
                    result_ty: type_id,
                    object: object_op,
                    field: field_name,
                    struct_type,
                },
            ));
        }

        // Field access extracts a sub-value from a struct — always Copy so it
        // can be used in multiple subsequent statements (e.g. two variable
        // initialisers referencing the same field).  Move semantics are only
        // needed when an entire struct/rvalue is consumed.
        (Operand::Copy(type_id, place), current_block)
    }

    /// Lower a return statement
    fn lower_return(
        &mut self,
        ret: &ReturnStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let (value, return_block) = if let Some(v) = &ret.return_value {
            let (op, b) = self.lower_consuming_expression(v.as_ref(), mir, block, true);
            (Some(op), b)
        } else {
            (None, block)
        };

        // Drop all active locals before returning, excluding the return value itself
        // This must happen before we get the mutable borrow
        self.drop_all_active_locals(mir, return_block, value.as_ref());

        if let Some(b) = mir.blocks.get_mut(return_block) {
            b.terminator = Terminator::Return { value };
        }

        let new_block = mir.add_block();
        new_block // unreachable block after return
    }

    fn lower_switch_statement(
        &mut self,
        switch_stmt: &SwitchStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let (disc_op, after_disc_block) =
            self.lower_expression(switch_stmt.discriminant.as_ref(), mir, block);
        let merge_block = mir.add_block();

        // Lower all arms first so their yielded operands can inform the result
        // local's type instead of hardcoding Number.
        let mut targets = Vec::new();
        let mut arm_infos: Vec<(i64, BlockId, Operand, BlockId)> = Vec::new();
        for arm in &switch_stmt.arms {
            let arm_block = mir.add_block();
            let value = if let Some(int_lit) =
                arm.value.as_ref().as_any().downcast_ref::<IntegerLiteral>()
            {
                int_lit.value
            } else {
                self.emit_diagnostic(
                    "قيمة حالة غير صحيحة في اختر: يجب أن تكون رقمًا صحيحًا".to_string(),
                );
                0i64
            };
            targets.push((value, arm_block));
            let (arm_op, arm_end) = self.lower_block_statement(&arm.body, mir, arm_block);
            arm_infos.push((value, arm_block, arm_op, arm_end));
        }
        let default_block = mir.add_block();
        let mut default_op: Option<Operand> = None;
        let mut default_end = default_block;
        if let Some(default) = &switch_stmt.default {
            let (op, end) = self.lower_block_statement(default, mir, default_block);
            default_op = Some(op);
            default_end = end;
        }

        let result_type = arm_infos
            .first()
            .and_then(|(_, _, op, _)| self.operand_shahin_type(op))
            .or_else(|| default_op.as_ref().and_then(|op| self.operand_shahin_type(op)))
            .map(|s| self.intern_type(s))
            .unwrap_or_else(|| self.semantic.number_type());
        let result_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(result_type, Mutability::Mutable, None);
        let result_place = Place::local_only(result_local);

        for (_, _, arm_op, arm_end) in &arm_infos {
            if let Some(b) = mir.blocks.get_mut(*arm_end) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(result_type, arm_op.clone()),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }
        }
        if let Some(b) = mir.blocks.get_mut(after_disc_block) {
            b.terminator = Terminator::SwitchInt {
                discr: disc_op,
                targets,
                otherwise: default_block,
            };
        }
        if let Some(default) = &switch_stmt.default {
            let _ = default;
            if let Some(op) = default_op {
                if let Some(b) = mir.blocks.get_mut(default_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(result_type, op),
                    ));
                    b.terminator = Terminator::Goto(merge_block);
                }
            }
        } else {
            if let Some(b) = mir.blocks.get_mut(default_block) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(0))),
                ));
                b.terminator = Terminator::Unreachable;
            }
        }
        (
            Operand::Copy(result_type, result_place),
            merge_block,
        )
    }

    /// Re-anchor a branch arm's carrier move record to the instruction that
    /// actually consumes it.
    ///
    /// The arm's tail is lowered while the arm block is still open, so the door
    /// anchors its `MirMoveRecord` at the block's then-current end. The value
    /// only lands in the branch's result local one step later — after the arm's
    /// scope-exit sweep has pushed its `StorageDead` — so the emitted `Move` sits
    /// at an index the record no longer names, and the Gate reads the emission as
    /// a Move produced outside the authority carrier (`OGA-UAM-FALSE-MOVE`).
    /// This is the same re-anchoring the assignment paths already do where an
    /// inserted `Drop` shifts the store (see the `field_needs_drop` sites).
    fn reanchor_branch_arm_move_record(
        &mut self,
        mir: &mut MirFunction,
        block: BlockId,
        operand: &Operand,
    ) {
        let Operand::Move(_, place) = operand else {
            return;
        };
        // Callers invoke this immediately *before* pushing the consuming
        // `Assign`, so the block's current length is exactly the index the
        // instruction — and therefore the emitted `Move` — will have.
        let statement = mir.blocks.get(block).map(|b| b.instructions.len());
        let Some(statement) = statement else {
            return;
        };
        if let Some(record) = mir
            .move_records
            .iter_mut()
            .rev()
            .find(|record| record.place == *place && record.location.block == block)
        {
            record.location.statement = statement;
            record.terminal = false;
        }
    }

    /// The normalizer rewrites `إذا` into a `ConditionalExpression`. Rebuild
    /// the equivalent `IfExpression` tree so the legacy lowering reuses its
    /// existing branch lowering instead of silently dropping the branch.
    fn lower_conditional_expression(
        &mut self,
        cond_expr: &ConditionalExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        if let Some(if_expr) = Self::conditional_to_if(cond_expr) {
            return self.lower_if_expression(&if_expr, mir, block);
        }
        if let Some(if_let) = Self::conditional_to_if_let(cond_expr) {
            return self.lower_if_let_expression(&if_let, mir, block);
        }
        if let Some(match_expr) = Self::conditional_to_match(cond_expr) {
            return self.lower_match_expression(&match_expr, mir, block);
        }
        if let Some(switch_stmt) = Self::conditional_to_switch(cond_expr) {
            return self.lower_switch_statement(&switch_stmt, mir, block);
        }
        use crate::diagnostic::{error_codes, DiagnosticBuilder};
        let diagnostic = DiagnosticBuilder::new(
            error_codes::MIR_INVALID_BLOCK,
            "AO-LEGACY-CONDITIONAL-UNSUPPORTED-01: normalized ConditionalExpression form is not supported by the legacy lowering — lowering is closed and no artifact is produced".to_string(),
        )
        .with_note(
            "The normalized conditional must be a pure Condition chain, one IfLet branch, a Pattern match with a discriminant, or a SwitchValue switch with a discriminant.",
        )
        .build();
        self.diagnostics.emit_fatal(diagnostic);
        (
            Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
            block,
        )
    }

    fn conditional_to_if_let(cond_expr: &ConditionalExpression) -> Option<IfLetExpression> {
        if cond_expr.discriminant.is_some() || cond_expr.branches.len() != 1 {
            return None;
        }
        let branch = cond_expr.branches.first()?;
        let ConditionalBranchKind::IfLet(pattern, initializer) = &branch.kind else {
            return None;
        };
        let consequence = Self::conditional_consequence_to_block(
            branch.consequence.as_ref(),
            &cond_expr.token,
            cond_expr.span,
        );
        let alternative = cond_expr.default.as_ref().map(|def| {
            Self::conditional_expr_to_statement(def.as_ref(), &cond_expr.token, cond_expr.span)
        });
        Some(IfLetExpression {
            token: cond_expr.token.clone(),
            pattern: pattern.clone(),
            initializer: initializer.clone_box(),
            consequence,
            alternative,
            span: cond_expr.span,
        })
    }

    fn conditional_to_match(cond_expr: &ConditionalExpression) -> Option<MatchExpression> {
        let discriminant = cond_expr.discriminant.as_ref()?;
        if cond_expr.branches.is_empty() {
            return None;
        }
        let mut arms = Vec::with_capacity(cond_expr.branches.len());
        for branch in &cond_expr.branches {
            let ConditionalBranchKind::Pattern(pattern) = &branch.kind else {
                return None;
            };
            arms.push(MatchArm {
                pattern: pattern.clone(),
                consequence: branch.consequence.clone_box(),
                span: cond_expr.span,
            });
        }
        Some(MatchExpression {
            token: cond_expr.token.clone(),
            expression: discriminant.clone_box(),
            arms,
            span: cond_expr.span,
        })
    }

    fn conditional_to_switch(cond_expr: &ConditionalExpression) -> Option<SwitchStatement> {
        let discriminant = cond_expr.discriminant.as_ref()?;
        if cond_expr.branches.is_empty() {
            return None;
        }
        let mut arms = Vec::with_capacity(cond_expr.branches.len());
        for branch in &cond_expr.branches {
            let ConditionalBranchKind::SwitchValue(value) = &branch.kind else {
                return None;
            };
            let body = Self::conditional_consequence_to_block(
                branch.consequence.as_ref(),
                &cond_expr.token,
                cond_expr.span,
            );
            arms.push(SwitchArm {
                value: value.clone_box(),
                body,
                span: cond_expr.span,
            });
        }
        let default = cond_expr.default.as_ref().map(|def| {
            Self::conditional_consequence_to_block(def.as_ref(), &cond_expr.token, cond_expr.span)
        });
        Some(SwitchStatement {
            token: cond_expr.token.clone(),
            discriminant: discriminant.clone_box(),
            arms,
            default,
            span: cond_expr.span,
        })
    }

    fn conditional_expr_to_statement(
        expr: &dyn Expression,
        token: &Token,
        span: SourceSpan,
    ) -> Box<dyn Statement> {
        if let Some(block_expr) = expr.as_any().downcast_ref::<BlockExpression>() {
            Box::new(block_expr.block.clone())
        } else {
            Box::new(ExpressionStatement {
                span,
                token: token.clone(),
                expression: Some(expr.clone_box()),
            })
        }
    }

    fn conditional_to_if(cond_expr: &ConditionalExpression) -> Option<IfExpression> {
        if cond_expr.discriminant.is_some() || cond_expr.branches.is_empty() {
            return None;
        }
        Self::conditional_branches_to_if(
            &cond_expr.branches,
            cond_expr.default.as_deref(),
            cond_expr.token.clone(),
            cond_expr.span,
        )
    }

    fn conditional_branches_to_if(
        branches: &[ConditionalBranch],
        default: Option<&dyn Expression>,
        token: Token,
        span: SourceSpan,
    ) -> Option<IfExpression> {
        let first = branches.first()?;
        let condition = match &first.kind {
            ConditionalBranchKind::Condition(condition) => condition.clone(),
            _ => return None,
        };
        let consequence =
            Self::conditional_consequence_to_block(first.consequence.as_ref(), &token, span);
        let alternative: Option<Box<dyn Statement>> = if branches.len() > 1 {
            let nested =
                Self::conditional_branches_to_if(&branches[1..], default, token.clone(), span)?;
            Some(Box::new(ExpressionStatement {
                span,
                token: token.clone(),
                expression: Some(Box::new(nested)),
            }))
        } else if let Some(def) = default {
            if let Some(nested_cond) = def.as_any().downcast_ref::<ConditionalExpression>() {
                let nested = Self::conditional_to_if(nested_cond)?;
                Some(Box::new(ExpressionStatement {
                    span,
                    token: token.clone(),
                    expression: Some(Box::new(nested)),
                }))
            } else {
                Some(Box::new(Self::conditional_consequence_to_block(
                    def, &token, span,
                )))
            }
        } else {
            None
        };
        Some(IfExpression {
            token,
            condition,
            consequence,
            alternative,
            span,
        })
    }

    fn conditional_consequence_to_block(
        expr: &dyn Expression,
        fallback_token: &Token,
        span: SourceSpan,
    ) -> BlockStatement {
        if let Some(block_expr) = expr.as_any().downcast_ref::<BlockExpression>() {
            return block_expr.block.clone();
        }
        BlockStatement {
            span,
            token: fallback_token.clone(),
            statements: vec![Box::new(ExpressionStatement {
                span,
                token: fallback_token.clone(),
                expression: Some(expr.clone_box()),
            })],
        }
    }

    fn lower_if_expression(
        &mut self,
        if_expr: &IfExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let (cond_op, cond_block) = self.lower_expression(if_expr.condition.as_ref(), mir, block);
        let moved_before_if = self.definitely_moved_locals.clone();

        let then_block = mir.add_block();
        let else_block = mir.add_block();
        let merge_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(cond_block) {
            b.terminator = Terminator::SwitchInt {
                discr: cond_op,
                targets: vec![(1, then_block)],
                otherwise: else_block,
            };
        }

        let (then_op, then_end) = self.lower_block_statement(&if_expr.consequence, mir, then_block);
        // D2-C1: a terminated consequence yields its JUMP TARGET, not a continuation.
        let then_terminated = self.last_block_terminated;
        let moved_after_then = self.definitely_moved_locals.clone();

        // Create result local if it's used as an expression (or just always for simplicity)
        let result_local = self.next_local_id;
        self.next_local_id += 1;
        let if_type = self.semantic.number_type();
        mir.add_local(if_type, Mutability::Mutable, None);
        let result_place = Place::local_only(result_local);

        if !then_terminated {
            self.reanchor_branch_arm_move_record(mir, then_end, &then_op);
            if let Some(b) = mir.blocks.get_mut(then_end) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(if_type, then_op),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }
        }

        if let Some(alt) = &if_expr.alternative {
            // else side
            self.definitely_moved_locals = moved_before_if.clone();
            let (else_op, else_end, else_terminated) =
                if let Some(block_stmt) = alt.as_any().downcast_ref::<BlockStatement>() {
                    let (op, end) = self.lower_block_statement(block_stmt, mir, else_block);
                    (op, end, self.last_block_terminated)
                } else {
                    // If it's a single statement (like another 'if'), lower it
                    let b = self.lower_statement(alt.as_ref(), mir, else_block);
                    let term = self.last_block_terminated;
                    (
                        Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                        b,
                        term,
                    )
                };

            if !else_terminated {
                self.reanchor_branch_arm_move_record(mir, else_end, &else_op);
                if let Some(b) = mir.blocks.get_mut(else_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(if_type, else_op),
                    ));
                    b.terminator = Terminator::Goto(merge_block);
                }
            }
            let moved_after_else = self.definitely_moved_locals.clone();
            self.definitely_moved_locals = match (then_terminated, else_terminated) {
                (false, false) => moved_after_then
                    .intersection(&moved_after_else)
                    .copied()
                    .collect(),
                (false, true) => moved_after_then,
                (true, false) => moved_after_else,
                (true, true) => moved_before_if.clone(),
            };
        } else {
            self.definitely_moved_locals = moved_before_if.clone();
            // implicit else
            if let Some(b) = mir.blocks.get_mut(else_block) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(
                        if_type,
                        Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                    ),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }
            self.definitely_moved_locals = if then_terminated {
                moved_before_if
            } else {
                moved_after_then
                    .intersection(&moved_before_if)
                    .copied()
                    .collect()
            };
        }

        // D2-C1: the `if` itself is a fallthrough construct (it continues at the
        // merge block), so it must not leak a termination signal from its branches.
        self.last_block_terminated = false;
        (Operand::Copy(if_type, result_place), merge_block)
    }

    fn lower_enum_constructor(
        &mut self,
        enum_ctor: &EnumConstructor,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let mut current_block = block;
        let enum_name = enum_ctor.enum_name.value.clone();
        let variant_name = enum_ctor.variant_name.value.clone();

        // Create a new local for the enum
        let local_id = self.next_local_id;
        self.next_local_id += 1;
        let type_id = self.intern_type(ShahinType::Enum(enum_name.clone(), Vec::new()));
        mir.add_local(type_id, Mutability::Immutable, None);
        let place = Place::local_only(local_id);

        // Find the variant discriminant from EnumVariantInfo
        let mut variant_discriminant = 0;
        let enum_lookup = self
            .lookup_by_name(&enum_name)
            .or_else(|| self.lookup_by_name(&enum_name.replace('\u{0647}', "\u{0629}")));
        if let Some(enum_tid) = enum_lookup {
            if let Some(ShahinType::Enum(_, variants)) = self.type_of(enum_tid) {
                for variant in variants.iter() {
                    if variant.name == variant_name {
                        variant_discriminant = variant.discriminant;
                        break;
                    }
                }
            }
        }

        // Lower arguments (simplified: only first argument into i64 data)
        let mut data_op = Operand::Constant(self.semantic.number_type(), Constant::Int(0));
        if !enum_ctor.arguments.is_empty() {
            let (op, next_b) =
                self.lower_expression(enum_ctor.arguments[0].as_ref(), mir, current_block);
            data_op = op;
            current_block = next_b;
        }

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct {
                    result_ty: type_id,
                    struct_type: format!("enum_{}", enum_name).clone(),
                    fields: vec![
                        (
                            "tag".to_string(),
                            Operand::Constant(
                                self.semantic.number_type(),
                                Constant::Int(variant_discriminant),
                            ),
                        ),
                        ("data".to_string(), data_op),
                    ],
                },
            ));
        }

        (Operand::Copy(type_id, place), current_block)
    }

    fn lower_match_expression(
        &mut self,
        match_expr: &MatchExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // AO-MATCH-SCRUTINEE-TEMP-LEAK-01 (measured 2026-11-10): an owned
        // scrutinee temporary (`طابق ف() { … }` over a `نتيجه<…>`/`خيار<…>`)
        // has no owner besides this expression. The enclosing block sweep skips
        // it when the match is that block's trailing expression
        // (`locals_before_last`), and the function-level sweep only destroys it
        // when EVERY path to the exit initialized it — a match nested inside an
        // `اذا` fails that intersection on the sibling branch. The temporary was
        // then owned and dropped nowhere (gate: OGA-DROP-MISSING-DROP). Its
        // lifetime ends where the match value is produced, so destroy it on the
        // one continuation every fall-through arm reaches. `Drop` removes it
        // from `definitely_initialized_locals_at_block_end`, and `scope_dropped`
        // tells every enclosing sweep this site already owns the destruction.
        let locals_before_scrutinee = self.next_local_id;
        let (val_op, val_block) = self.lower_expression(match_expr.expression.as_ref(), mir, block);
        let scrutinee_owned_temp: Option<LocalId> = match &val_op {
            Operand::Copy(_, place) if place.projection().is_empty() => {
                let local = place.local();
                (local >= locals_before_scrutinee
                    && local >= mir.param_count
                    && self.needs_drop(local, mir))
                .then_some(local)
            }
            _ => None,
        };

        let merge_block = mir.add_block();
        let mut current_eval_block = val_block;

        let result_local_id = self.next_local_id;
        self.next_local_id += 1;
        let var_type = self.semantic.number_type();
        mir.add_local(var_type, Mutability::Mutable, None);
        let result_place = Place::local_only(result_local_id);

        // AO-LEGACY-MATCH-VARIANT-PATTERN-01: a bare identifier arm is a
        // binding pattern, which in this lowering is an unconditional match.
        // When the scrutinee is a by-name enum and the identifier is one of
        // its variants, the programmer means the variant, not a catch-all.
        // Resolving it here keeps `طابق الدور { مدير => … موظف => … }` from
        // silently turning the first arm into a wildcard and every later arm
        // into dead code.
        let scrutinee_enum: Option<(String, Vec<String>)> = match &val_op {
            Operand::Copy(ty, _) | Operand::Move(ty, _) | Operand::Constant(ty, _) => {
                self.type_of(*ty).and_then(|ty| match ty {
                    ShahinType::Enum(name, variants) => Some((
                        name.clone(),
                        variants.iter().map(|v| v.name.clone()).collect(),
                    )),
                    _ => None,
                })
            }
        };

        // AO-LEGACY-MATCH-BUILTIN-INSTANCE-01 (cont.): the scrutinee's own
        // type names the concrete Option/Result instance whose canonical layout
        // the constructor wrote. Both tag/payload projections below must address
        // through that instance, never through the pattern's bare enum name.
        let scrutinee_value_ty = self.operand_shahin_type(&val_op);
        let scrutinee_builtin_instance = scrutinee_value_ty
            .as_ref()
            .and_then(|ty| self.builtin_enum_instance_name_of(ty));

        // AO-LEGACY-MATCH-EXHAUSTIVE-FALLTHROUGH-01 (measured 2026-11-09):
        // every match lowers a final "no arm matched" block that jumps to
        // `merge_block`, where the result local is read. The result is assigned
        // only by arm bodies, so that fall-through read uninitialized storage
        // whenever the analysis could still reach the block — e.g. an inner
        // `طابق` over `خيار<عدد>` whose two arms cover both tags: the compiler
        // tracks no tag range, so "tag == 2" stayed a reachable path and both
        // maybe-uninit engines reported `استخدام متغير غير مُهيأ` on a program
        // whose arms are exhaustive (`بعض(بعض(3))`).
        //
        // Resolve the arm patterns once, here, and prove coverage against the
        // scrutinee's CLOSED variant set. Only a proven-exhaustive match turns
        // the fall-through into `Unreachable` (a real trap, never a value read
        // from uninitialized memory); a match that can genuinely fall through
        // keeps `Goto(merge_block)` so the uninit diagnostic still fires.
        let resolved_patterns: Vec<std::borrow::Cow<'_, Pattern>> = match_expr
            .arms
            .iter()
            .map(|arm| match &arm.pattern {
                Pattern::Binding(name)
                    if scrutinee_enum
                        .as_ref()
                        .is_some_and(|(_, variants)| variants.iter().any(|v| v == name)) =>
                {
                    let enum_name = scrutinee_enum
                        .as_ref()
                        .map(|(name, _)| name.clone())
                        .unwrap_or_default();
                    std::borrow::Cow::Owned(Pattern::EnumUnit {
                        enum_name,
                        variant: name.clone(),
                    })
                }
                other => std::borrow::Cow::Borrowed(other),
            })
            .collect();

        let closed_variants: Option<Vec<String>> =
            match (&scrutinee_enum, &scrutinee_builtin_instance) {
                (Some((_, variants)), _) => Some(variants.clone()),
                (None, Some(instance)) => {
                    let base = instance.split('<').next().unwrap_or(instance.as_str());
                    let base_norm = crate::trait_checker::normalize_arabic_name(base);
                    let is_optional = ["خيار", "اختياري", "option", "Optional"]
                        .iter()
                        .any(|n| crate::trait_checker::normalize_arabic_name(n) == base_norm);
                    let is_result = ["نتيجه", "نتيجة", "result", "Result"]
                        .iter()
                        .any(|n| crate::trait_checker::normalize_arabic_name(n) == base_norm);
                    if is_optional {
                        Some(vec!["بعض".to_string(), "لا_شيء".to_string()])
                    } else if is_result {
                        Some(vec!["نجاح".to_string(), "فشل".to_string()])
                    } else {
                        None
                    }
                }
                _ => None,
            };

        let has_catch_all = resolved_patterns.iter().any(|p| {
            matches!(
                p.as_ref(),
                Pattern::Wildcard
                    | Pattern::Binding(_)
                    | Pattern::StrLiteral(_)
                    | Pattern::Struct { .. }
                    | Pattern::Array { .. }
                    | Pattern::Range { .. }
                    | Pattern::Or(_)
            )
        });
        // Spelling authority: the parser emits `لا_شئ` (Token::None arm) while
        // user source may spell `لا_شيء`; `normalize_arabic_name` does NOT unify
        // hamza forms. Coverage therefore compares canonical discriminants via
        // `builtin_variant_discriminant` — the same single source the arm loop
        // uses — instead of a second, divergent spelling table.
        let builtin_base = scrutinee_builtin_instance
            .as_ref()
            .map(|inst| inst.split('<').next().unwrap_or(inst.as_str()).to_string());
        let covers_closed_set = closed_variants.as_ref().is_some_and(|variants| {
            variants.iter().all(|v| {
                resolved_patterns.iter().any(|p| match p.as_ref() {
                    Pattern::EnumUnit { variant, .. } | Pattern::EnumTuple { variant, .. } => {
                        match (&builtin_base, scrutinee_enum.is_some()) {
                            (Some(base), false) => {
                                match (
                                    Self::builtin_variant_discriminant(base, variant),
                                    Self::builtin_variant_discriminant(base, v),
                                ) {
                                    (Some(a), Some(b)) => a == b,
                                    _ => variant == v,
                                }
                            }
                            _ => variant == v,
                        }
                    }
                    _ => false,
                })
            })
        });
        let arms_exhaustive = has_catch_all || covers_closed_set;

        for (arm, resolved_pattern) in match_expr.arms.iter().zip(resolved_patterns.iter()) {
            let arm_body_block = mir.add_block();
            let next_eval_block = mir.add_block();

            match resolved_pattern.as_ref() {
                Pattern::Wildcard => {
                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.terminator = Terminator::Goto(arm_body_block);
                    }
                }
                Pattern::IntLiteral(v) => {
                    let cond_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    let bool_type = self.semantic.boolean_type();
                    mir.add_local(bool_type, Mutability::Immutable, None);
                    let cond_place = Place::local_only(cond_local_id);

                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.push_instruction(Instruction::Assign(
                            cond_place.clone(),
                            Rvalue::BinaryOp(
                                bool_type,
                                BinaryOp::Eq,
                                val_op.clone(),
                                Operand::Constant(self.semantic.number_type(), Constant::Int(*v)),
                            ),
                        ));
                        b.terminator = Terminator::SwitchInt {
                            discr: Operand::Copy(bool_type, cond_place),
                            targets: vec![(1, arm_body_block)],
                            otherwise: next_eval_block,
                        };
                    }
                }
                Pattern::BoolLiteral(v) => {
                    let cond_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    let bool_type = self.semantic.boolean_type();
                    mir.add_local(bool_type, Mutability::Immutable, None);
                    let cond_place = Place::local_only(cond_local_id);

                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.push_instruction(Instruction::Assign(
                            cond_place.clone(),
                            Rvalue::BinaryOp(
                                bool_type,
                                BinaryOp::Eq,
                                val_op.clone(),
                                Operand::Constant(
                                    self.semantic.number_type(),
                                    Constant::Int(if *v { 1 } else { 0 }),
                                ),
                            ),
                        ));
                        b.terminator = Terminator::SwitchInt {
                            discr: Operand::Copy(bool_type, cond_place),
                            targets: vec![(1, arm_body_block)],
                            otherwise: next_eval_block,
                        };
                    }
                }
                Pattern::Binding(name) => {
                    // Bind the value and go to arm body
                    let local_id = self.next_local_id;
                    self.next_local_id += 1;
                    mir.add_local(
                        self.semantic.number_type(),
                        Mutability::Immutable,
                        Some(name.clone()),
                    );
                    self.define_var(name.clone(), local_id);

                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.push_instruction(Instruction::Assign(
                            Place::local_only(local_id),
                            Rvalue::Use(self.semantic.number_type(), val_op.clone()),
                        ));
                        b.terminator = Terminator::Goto(arm_body_block);
                    }
                }
                Pattern::EnumUnit { enum_name, variant } => {
                    let actual_enum_name = enum_name.clone();

                    // AO-LEGACY-MATCH-BUILTIN-INSTANCE-01: a builtin
                    // Option/Result scrutinee names a CONCRETE instance. The
                    // bare `enum_خيار` fallback addresses `{ i64, i64 }`, while
                    // the constructor wrote `{ payload, i1 tag }` — the tag read
                    // then lands on the payload, the switch never matches and a
                    // correct program prints nothing and exits 0 (measured on
                    // `طابق س { بعض(ق) => … لا_شيء => … }`).
                    let aggregate_struct_type = match &scrutinee_builtin_instance {
                        Some(instance) => format!("enum_{}", instance),
                        None => format!("enum_{}", actual_enum_name),
                    };

                    let tag_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    mir.add_local(self.semantic.number_type(), Mutability::Immutable, None);
                    let tag_place = Place::local_only(tag_local_id);

                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.push_instruction(Instruction::Assign(
                            tag_place.clone(),
                            Rvalue::FieldAccess {
                                result_ty: self.semantic.number_type(),
                                object: val_op.clone(),
                                field: "tag".to_string(),
                                struct_type: aggregate_struct_type,
                            },
                        ));
                    }

                    // AO-LEGACY-MATCH-BUILTIN-DISCRIMINANT-01: a builtin family
                    // has no user enum entry to read a discriminant from, and
                    // its tags are fixed by the constructors.
                    let mut variant_discriminant =
                        Self::builtin_variant_discriminant(&actual_enum_name, variant).unwrap_or(0);
                    if let Some(type_id) = self.lookup_by_name(&actual_enum_name) {
                        if let Some(ShahinType::Enum(_, variants)) = self.type_of(type_id) {
                            for v in variants.iter() {
                                if v.name == *variant {
                                    variant_discriminant = v.discriminant;
                                    break;
                                }
                            }
                        }
                    }

                    // Enum tag read: a fresh discriminant temp (Copy-class); the
                    // value is only read (SwitchInt), never consumed by a
                    // canonical transfer host. Copy, not Move.
                    let tag_op = Operand::Copy(self.semantic.number_type(), tag_place);
                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.terminator = Terminator::SwitchInt {
                            discr: tag_op,
                            targets: vec![(variant_discriminant, arm_body_block)],
                            otherwise: next_eval_block,
                        };
                    }
                }
                Pattern::EnumTuple {
                    enum_name,
                    variant,
                    bindings,
                } => {
                    let actual_enum_name = enum_name.clone();

                    // AO-LEGACY-MATCH-BUILTIN-INSTANCE-01: address the
                    // scrutinee through its CONCRETE instance, exactly as the
                    // constructor wrote it. A bare `enum_خيار` resolves to the
                    // `{ i64, i64 }` tagged fallback, so the tag read lands on
                    // the payload (`{ payload, i1 tag }`) and no arm matches.
                    let aggregate_struct_type = match &scrutinee_builtin_instance {
                        Some(instance) => format!("enum_{}", instance),
                        None => format!("enum_{}", actual_enum_name),
                    };

                    let mut variant_discriminant =
                        Self::builtin_variant_discriminant(&actual_enum_name, variant).unwrap_or(0);
                    if let Some(type_id) = self.lookup_by_name(&actual_enum_name) {
                        if let Some(ShahinType::Enum(_, variants)) = self.type_of(type_id) {
                            for v in variants.iter() {
                                if v.name == *variant {
                                    variant_discriminant = v.discriminant;
                                    break;
                                }
                            }
                        }
                    }
                    // The builtin payload slot follows the constructor's rule:
                    // بعض/نجاح write slot 0, فشل writes slot 1, and the variant
                    // discriminant numbers them in the same order.
                    let builtin_payload_slot = scrutinee_builtin_instance
                        .as_ref()
                        .map(|_| variant_discriminant.max(0) as usize);

                    // Extract tag
                    let tag_local_id = self.next_local_id;
                    self.next_local_id += 1;
                    mir.add_local(self.semantic.number_type(), Mutability::Immutable, None);
                    let tag_place = Place::local_only(tag_local_id);

                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.push_instruction(Instruction::Assign(
                            tag_place.clone(),
                            Rvalue::FieldAccess {
                                result_ty: self.semantic.number_type(),
                                object: val_op.clone(),
                                field: "tag".to_string(),
                                struct_type: aggregate_struct_type.clone(),
                            },
                        ));
                    }

                    // Bind the payload
                    if !bindings.is_empty() {
                        let binding_name = bindings[0].clone();
                        let payload_local_id = self.next_local_id;
                        self.next_local_id += 1;

                        // AO-LEGACY-MATCH-PAYLOAD-TYPE-01: a builtin instance
                        // names its payload slot; the old fallback read the
                        // `tag` field into the binding and typed it Number, so a
                        // `نص` payload was printed as an address.
                        let builtin_payload_ty = builtin_payload_slot.and_then(|slot| {
                            match (&scrutinee_value_ty, slot) {
                                (Some(ShahinType::Optional(inner)), 0) => Some((**inner).clone()),
                                (Some(ShahinType::Generic(_, params)), slot) => {
                                    params.get(slot).cloned()
                                }
                                _ => None,
                            }
                        });
                        let payload_shahin_ty =
                            builtin_payload_ty.clone().unwrap_or(ShahinType::Number);

                        let payload_type_id = self.intern_type(payload_shahin_ty);
                        mir.add_local(
                            payload_type_id,
                            Mutability::Immutable,
                            Some(binding_name.clone()),
                        );
                        self.define_var(binding_name.clone(), payload_local_id);

                        let payload_field = match builtin_payload_slot {
                            Some(slot) => format!("data{}", slot),
                            None => "tag".to_string(),
                        };

                        let payload_place = Place::local_only(payload_local_id);
                        // Add extraction in the matching block (ideally should be in arm_body_block to not extract if false, but doing it before conditional is okay for simple cases)
                        if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                            b.push_instruction(Instruction::Assign(
                                payload_place.clone(),
                                Rvalue::FieldAccess {
                                    result_ty: payload_type_id,
                                    object: val_op.clone(),
                                    field: payload_field,
                                    struct_type: aggregate_struct_type,
                                },
                            ));
                        }
                    }

                    // Enum tag read: a fresh discriminant temp (Copy-class); the
                    // value is only read (SwitchInt), never consumed by a
                    // canonical transfer host. Copy, not Move.
                    let tag_op = Operand::Copy(self.semantic.number_type(), tag_place);
                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.terminator = Terminator::SwitchInt {
                            discr: tag_op,
                            targets: vec![(variant_discriminant, arm_body_block)],
                            otherwise: next_eval_block,
                        };
                    }
                }
                // Handle other pattern variants - not yet supported
                Pattern::StrLiteral(_)
                | Pattern::Struct { .. }
                | Pattern::Array { .. }
                | Pattern::Range { .. }
                | Pattern::Or(_) => {
                    // For now, treat as wildcard (accept any value)
                    if let Some(b) = mir.blocks.get_mut(current_eval_block) {
                        b.terminator = Terminator::Goto(arm_body_block);
                    }
                }
            }

            let (conseq_op, conseq_block) =
                self.lower_expression(arm.consequence.as_ref(), mir, arm_body_block);
            self.reanchor_branch_arm_move_record(mir, conseq_block, &conseq_op);
            if let Some(b) = mir.blocks.get_mut(conseq_block) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(var_type, conseq_op),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }

            current_eval_block = next_eval_block;
        }

        if let Some(b) = mir.blocks.get_mut(current_eval_block) {
            b.terminator = if arms_exhaustive {
                Terminator::Unreachable
            } else {
                Terminator::Goto(merge_block)
            };
        }

        // AO-MATCH-SCRUTINEE-TEMP-LEAK-01: the scrutinee temporary dies when the
        // match value is produced. A `Move` out of it (recorded in
        // `moved_locals`) or a destruction already scheduled elsewhere
        // (`scope_dropped`) keeps the sweep's hands off it.
        if let Some(temp_local) = scrutinee_owned_temp.filter(|local| {
            !self.moved_locals.contains(local) && !self.scope_dropped.contains(local)
        }) {
            if let Some(b) = mir.blocks.get_mut(merge_block) {
                b.push_instruction(Instruction::Drop(
                    Place::local_only(temp_local),
                    crate::mir::DROP_ID_UNASSIGNED,
                ));
            }
            self.scope_dropped.insert(temp_local);
        }

        (Operand::Copy(var_type, result_place), merge_block)
    }

    fn lower_while_expression(
        &mut self,
        while_expr: &WhileExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let cond_block = mir.add_block();
        let body_block = mir.add_block();
        let exit_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        let (cond_op, cond_eval_block) =
            self.lower_expression(while_expr.condition.as_ref(), mir, cond_block);

        if let Some(b) = mir.blocks.get_mut(cond_eval_block) {
            b.terminator = Terminator::SwitchInt {
                discr: cond_op,
                targets: vec![(1, body_block)],
                otherwise: exit_block,
            };
        }

        // Push loop targets for break/continue
        self.loop_target_stack.push((exit_block, cond_block));
        self.loop_scope_base.push(self.scope_locals.len());
        let (_, body_end) = self.lower_block_statement(&while_expr.body, mir, body_block);
        // D2-C1: a terminated body yields its jump target -- writing Goto(cond) there
        // would turn the loop exit into a back edge (infinite loop).
        let body_terminated = self.last_block_terminated;
        self.loop_target_stack.pop();
        self.loop_scope_base.pop();

        if !body_terminated {
            if let Some(b) = mir.blocks.get_mut(body_end) {
                b.terminator = Terminator::Goto(cond_block);
            }
        }

        exit_block
    }

    /// Lower a builtin Option/Result constructor to the ONE canonical tagged
    /// aggregate (`enum_<instance>`) that `mir_to_ir` resolves for both the
    /// value and its `tag` / `data<N>` projections.
    ///
    /// `slot_count` is the instance's declared payload slot count (1 for
    /// `خيار<T>`, 2 for `نتيجه<T, E>`), `first_slot` the slot the first payload
    /// occupies (`نجاح` → 0, `فشل` → 1), and every other slot is zeroed so no
    /// arm can observe uninitialised memory.
    #[allow(clippy::too_many_arguments)]
    fn lower_builtin_enum_value(
        &mut self,
        instance_name: &str,
        slot_count: usize,
        discriminant: i64,
        first_slot: usize,
        payloads: Vec<Operand>,
        result_ty: TypeId,
        mir: &mut MirFunction,
        block: BlockId,
        dest: Option<Place>,
    ) -> (Operand, BlockId) {
        let num_tid = self.semantic.number_type();

        // A binding's own slot is used when the caller offered one: the
        // aggregate is then BUILT there and the binding is its only owner (no
        // temporary to copy out of and nothing to retire). `mir_to_ir` stores
        // struct constructs to their destination in place.
        let place = match dest {
            Some(place) if place.is_simple() => place,
            _ => {
                let local_id = self.next_local_id;
                self.next_local_id += 1;
                mir.add_local(result_ty, Mutability::Immutable, None);
                Place::local_only(local_id)
            }
        };

        let mut fields: Vec<(String, Operand)> = vec![(
            "tag".to_string(),
            Operand::Constant(num_tid, Constant::Int(discriminant)),
        )];
        for slot in 0..slot_count {
            let operand = if slot >= first_slot {
                payloads.get(slot - first_slot).cloned()
            } else {
                None
            }
            .unwrap_or(Operand::Constant(num_tid, Constant::Int(0)));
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

    /// Lower a builtin Option constructor (`بعض(ق)` / `لا_شيء`) to the ONE
    /// canonical tagged aggregate that `mir_to_ir` resolves for both the value
    /// and its `tag` / `data0` projections.
    ///
    /// Instance precedence, mirroring the arena route (`option_instance_name`):
    /// the binding's declared type (the destination hint), then the payload's
    /// own type, then the enclosing function's declared return type. Anything
    /// else fails closed: the canonical layout's width comes from the instance,
    /// so guessing one writes a layout that disagrees with the declared type.
    fn lower_builtin_option_ctor(
        &mut self,
        payload: Option<&dyn Expression>,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let discarded = |this: &mut Self| {
            (
                Operand::Constant(this.semantic.number_type(), Constant::Int(0)),
                block,
            )
        };

        // Take the binding hint unconditionally: a nested constructor in the
        // payload must not inherit the outer binding's slot.
        let hinted = self.call_dest_hint.take();
        let hint_ty = hinted
            .as_ref()
            .and_then(|place| {
                place
                    .is_simple()
                    .then(|| {
                        mir.locals
                            .get(place.local())
                            .and_then(|decl| self.type_of(decl.ty))
                    })
                    .flatten()
            })
            .or_else(|| self.assign_type_hint.clone());
        let hint_instance = hint_ty
            .as_ref()
            .and_then(|ty| self.builtin_enum_instance_name_of(ty));
        if hinted.is_some() && hint_instance.is_none() {
            self.emit_unsupported_option_instance(
                "بعض/لا_شيء مربوطة بنوع مُعلن",
                "نوع الربط المُعلن ليس خياراً/نتيجةً بحمولة قابلة للحل",
            );
            return discarded(self);
        }

        let mut cur_block = block;
        let mut payloads: Vec<Operand> = Vec::new();
        let mut payload_ty = None;
        if let Some(p) = payload {
            let (op, nb) = self.lower_consuming_expression(p, mir, cur_block, false);
            cur_block = nb;
            payload_ty = self.operand_shahin_type(&op);
            payloads.push(op);
        }

        let resolved: Option<(TypeId, String)> = match (hint_ty, hint_instance) {
            (Some(ty), Some(inst)) => Some((self.intern_type(ty), inst)),
            _ => {
                if let Some(pt) = payload_ty {
                    let ty = ShahinType::Optional(Box::new(pt));
                    self.builtin_enum_instance_name_of(&ty)
                        .map(|inst| (self.intern_type(ty.clone()), inst))
                } else {
                    // `لا_شيء` with no binding type: the enclosing function's
                    // declared return type is the only place the payload is known.
                    mir.return_type.and_then(|rt| {
                        self.type_of(rt).and_then(|ty| {
                            self.builtin_enum_instance_name_of(&ty)
                                .map(|inst| (rt, inst))
                        })
                    })
                }
            }
        };

        let Some((result_ty, instance)) = resolved else {
            self.emit_unsupported_option_instance(
                "بعض/لا_شيء",
                "لا نوع ربط ولا حمولة ولا نوع إرجاع يحسم نسخة خيار/نتيجة",
            );
            return discarded(self);
        };

        let discriminant = if payload.is_some() { 0 } else { 1 };
        self.lower_builtin_enum_value(
            &instance,
            1,
            discriminant,
            0,
            payloads,
            result_ty,
            mir,
            cur_block,
            hinted,
        )
    }

    /// Lower `نجاح(ق)` / `فشل(خ)` to the canonical `enum_نتيجه<…>` aggregate.
    ///
    /// Unlike `بعض`, a Result carries TWO slot types and a single argument
    /// names only one of them, so the instance can only come from a declared
    /// type: the binding's (destination hint) or the enclosing function's
    /// return. With neither, lowering fails closed instead of guessing `E`.
    fn lower_builtin_result_ctor(
        &mut self,
        first_slot: usize,
        discriminant: i64,
        arguments: &[Box<dyn Expression>],
        dest: Option<Place>,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let fail = |this: &mut Self, why: &str| {
            this.emit_unsupported_option_instance("نجاح/فشل", why);
            (
                Operand::Constant(this.semantic.number_type(), Constant::Int(0)),
                block,
            )
        };

        if arguments.len() != 1 {
            return fail(self, "إنشاء النتيجة يتطلب وسيطاً واحداً");
        }

        let dest_ty = dest
            .as_ref()
            .filter(|place| place.is_simple())
            .and_then(|place| {
                mir.locals
                    .get(place.local())
                    .and_then(|decl| self.type_of(decl.ty))
            });
        let declared = dest_ty
            .filter(|ty| self.builtin_enum_instance_name_of(ty).is_some())
            .or_else(|| {
                self.assign_type_hint
                    .clone()
                    .filter(|ty| self.builtin_enum_instance_name_of(ty).is_some())
            })
            .or_else(|| {
                mir.return_type
                    .and_then(|rt| self.type_of(rt))
                    .filter(|ty| self.builtin_enum_instance_name_of(ty).is_some())
            });
        let Some(declared_ty) = declared else {
            return fail(self, "لا نوع ربط ولا نوع إرجاع يحسم نوع الخطأ في النتيجة");
        };
        let Some(instance) = self.builtin_enum_instance_name_of(&declared_ty) else {
            return fail(self, "نوع النتيجة المُعلن غير قابل للحل");
        };
        let result_ty = self.intern_type(declared_ty);

        let (payload_op, cur_block) =
            self.lower_consuming_expression(arguments[0].as_ref(), mir, block, false);
        self.lower_builtin_enum_value(
            &instance,
            2,
            discriminant,
            first_slot,
            vec![payload_op],
            result_ty,
            mir,
            cur_block,
            dest,
        )
    }

    /// The payload type of a builtin Option/Result aggregate, or `None` when
    /// `ty` is neither. Optional yields its single payload; Result yields the
    /// Ok payload, which is the value an `اذا دع` binding narrows to on both
    /// routes (the analyzer registers `Result(ok, _) => ok`).
    fn builtin_payload_type_of(&self, ty: &ShahinType) -> Option<ShahinType> {
        match ty {
            ShahinType::Optional(inner) => Some((**inner).clone()),
            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                match (base.as_str(), params.len()) {
                    ("خيار" | "اختياري" | "option" | "Optional", 1) => {
                        Some(params[0].clone())
                    }
                    ("نتيجه" | "نتيجة" | "result" | "Result", 2) => {
                        Some(params[0].clone())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Lower `اذا دع نمط = قيمة { … } [والا …]`.
    ///
    /// The consequence only runs when the canonical tag says the payload is
    /// present (`بعض`/`نجاح` = 0), and inside it the binding names a NARROWED
    /// payload (`data0`), never the whole aggregate. Before this, the arm ran
    /// unconditionally against a `Unknown`-typed copy of the initializer: the
    /// `والا` branch also ran, the narrowed value was never bound, and the
    /// aggregate's owned payload was dropped nowhere (the measured
    /// `OGA-DROP-MISSING-DROP` on every Option-returning function).
    fn lower_if_let_expression(
        &mut self,
        if_let_expr: &IfLetExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let (init_op, init_block) =
            self.lower_expression(if_let_expr.initializer.as_ref(), mir, block);

        // Only a binding pattern can be served: any other pattern needs a
        // narrowing rule this lowering does not implement. Fail closed rather
        // than run the arm with the wrong subject.
        let binding = match &if_let_expr.pattern {
            Pattern::Binding(name) => name.clone(),
            _ => {
                use crate::diagnostic::{error_codes, DiagnosticBuilder};
                let diagnostic = DiagnosticBuilder::new(
                    error_codes::MIR_UNSUPPORTED_IF_LET_PATTERN,
                    "AO-LEGACY-IFLET-PATTERN-UNSUPPORTED-01: نمط `اذا دع` غير مدعوم — \
                     الإنزال مُغلق ولم يُولَّد أي أثر"
                        .to_string(),
                )
                .with_note(
                    "المسار الافتراضي ينزل `اذا دع اسم = …` فقط؛ الأنماط المركّبة تتطلب قاعدة \
                     تضييق غير منفّذة هنا، وتشغيل الفرع بموضوع خاطئ أسوأ من الرفض.",
                )
                .build();
                self.diagnostics.emit_fatal(diagnostic);
                return (
                    Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                    init_block,
                );
            }
        };

        let Some(init_ty) = self.operand_shahin_type(&init_op) else {
            self.emit_unsupported_option_instance(
                "اذا دع",
                "نوع القيمة المفحوصة غير معروف فلا نسخة خيار/نتيجة تُحلّ",
            );
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                init_block,
            );
        };
        let (Some(instance), Some(payload_shahin)) = (
            self.builtin_enum_instance_name_of(&init_ty),
            self.builtin_payload_type_of(&init_ty),
        ) else {
            self.emit_unsupported_option_instance(
                "اذا دع",
                "القيمة المفحوصة ليست خياراً/نتيجةً بحمولة قابلة للحل",
            );
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                init_block,
            );
        };

        let num_tid = self.semantic.number_type();
        let enum_struct_type = format!("enum_{}", instance);
        let moved_before_iflet = self.definitely_moved_locals.clone();

        let then_block = mir.add_block();
        let else_block = mir.add_block();
        let merge_block = mir.add_block();

        // The tag is read through a fresh integer temporary, exactly like the
        // arena route: a `Move` of the aggregate here would create a
        // carrier-less ownership event on the scrutinee.
        let tag_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(num_tid, Mutability::Immutable, None);
        let tag_place = Place::local_only(tag_local);
        if let Some(b) = mir.blocks.get_mut(init_block) {
            b.push_instruction(Instruction::Assign(
                tag_place.clone(),
                Rvalue::FieldAccess {
                    result_ty: num_tid,
                    object: init_op.clone(),
                    field: "tag".to_string(),
                    struct_type: enum_struct_type.clone(),
                },
            ));
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(num_tid, tag_place),
                targets: vec![(0, then_block)],
                otherwise: else_block,
            };
        }

        // ---- القسم الموجب: ربط الاسم بالحمولة المضيَّقة ----
        self.enter_scope();
        let payload_tid = self.intern_type(payload_shahin);
        let payload_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(payload_tid, Mutability::Immutable, None);
        let payload_place = Place::local_only(payload_local);
        if let Some(b) = mir.blocks.get_mut(then_block) {
            b.push_instruction(Instruction::Assign(
                payload_place.clone(),
                Rvalue::FieldAccess {
                    result_ty: payload_tid,
                    object: init_op,
                    field: "data0".to_string(),
                    struct_type: enum_struct_type.clone(),
                },
            ));
        }
        self.define_var(binding, payload_local);

        let (then_op, then_end) = self.lower_block_statement(&if_let_expr.consequence, mir, then_block);
        let result_type = self
            .operand_shahin_type(&then_op)
            .map(|s| self.intern_type(s))
            .unwrap_or_else(|| self.semantic.number_type());
        let result_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(result_type, Mutability::Mutable, None);
        let result_place = Place::local_only(result_local);
        let then_terminated = self.last_block_terminated;
        let moved_after_then = self.definitely_moved_locals.clone();
        if !then_terminated {
            // The narrowed value dies with the arm when the body did not move it
            // on. `scope_dropped` keeps the enclosing block's sweep (and the
            // function cleanup) from destroying it a second time.
            if self.needs_drop(payload_local, mir) && !self.moved_locals.contains(&payload_local) {
                if let Some(b) = mir.blocks.get_mut(then_end) {
                    b.push_instruction(Instruction::Drop(
                        Place::local_only(payload_local),
                        crate::mir::DROP_ID_UNASSIGNED,
                    ));
                }
                self.scope_dropped.insert(payload_local);
            }
            if let Some(b) = mir.blocks.get_mut(then_end) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(result_type, then_op),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }
        }
        self.exit_scope();

        // ---- قسم `والا` (أو السقوط المباشر إلى الدمج) ----
        self.definitely_moved_locals = moved_before_iflet.clone();
        let else_terminated = if let Some(alt) = &if_let_expr.alternative {
            let mut else_op = Operand::Constant(result_type, Constant::Int(0));
            let (_, else_end, terminated) =
                if let Some(block_stmt) = alt.as_any().downcast_ref::<BlockStatement>() {
                    let (op, end) = self.lower_block_statement(block_stmt, mir, else_block);
                    else_op = op;
                    ((), end, self.last_block_terminated)
                } else {
                    let end = self.lower_statement(alt.as_ref(), mir, else_block);
                    ((), end, self.last_block_terminated)
                };
            if !terminated {
                if let Some(b) = mir.blocks.get_mut(else_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(result_type, else_op),
                    ));
                    b.terminator = Terminator::Goto(merge_block);
                }
            }
            terminated
        } else {
            if let Some(b) = mir.blocks.get_mut(else_block) {
                b.push_instruction(Instruction::Assign(
                    result_place.clone(),
                    Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(0))),
                ));
                b.terminator = Terminator::Goto(merge_block);
            }
            false
        };

        let moved_after_else = self.definitely_moved_locals.clone();
        self.definitely_moved_locals = match (then_terminated, else_terminated) {
            (false, false) => moved_after_then
                .intersection(&moved_after_else)
                .copied()
                .collect(),
            (false, true) => moved_after_then,
            (true, false) => moved_after_else,
            (true, true) => moved_before_iflet,
        };

        // A fallthrough expression: it continues at the merge block.
        self.last_block_terminated = false;
        (
            Operand::Copy(result_type, result_place),
            merge_block,
        )
    }

    fn lower_while_let_expression(
        &mut self,
        while_let_expr: &WhileLetExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        // For now, implement a simple version:
        // 1. Evaluate the initializer
        // 2. Create a new local variable for the binding
        // 3. Loop: execute body if condition is truthy

        // For a proper implementation, we'd check if the value is Some/true
        // For now, we'll just create a simple while loop

        let cond_block = mir.add_block();
        let body_block = mir.add_block();
        let exit_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        // Evaluate the initializer in the condition block
        let (init_op, init_block) =
            self.lower_expression(while_let_expr.initializer.as_ref(), mir, cond_block);

        // Create a local variable for the binding
        let local_id = self.next_local_id;
        self.next_local_id += 1;
        let var_type = self.semantic.unknown_type();
        mir.add_local(var_type, Mutability::Mutable, None);

        // Define the variable in our local scope
        if let Pattern::Binding(name) = &while_let_expr.pattern {
            self.define_var(name.clone(), local_id);
        }

        // Assign the initializer to the local variable
        let place = Place::local_only(local_id);
        if let Some(b) = mir.blocks.get_mut(init_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::Use(var_type, init_op.clone()),
            ));
        }

        // Check the condition - for now, always true (loop continues)
        if let Some(b) = mir.blocks.get_mut(init_block) {
            b.terminator = Terminator::SwitchInt {
                discr: init_op,
                targets: vec![(1, body_block)],
                otherwise: exit_block,
            };
        }

        // Lower the body block with loop targets for break/continue
        self.loop_target_stack.push((exit_block, cond_block));
        self.loop_scope_base.push(self.scope_locals.len());
        let (_, body_end) = self.lower_block_statement(&while_let_expr.body, mir, body_block);
        // D2-C1: see lower_while_expression.
        let body_terminated = self.last_block_terminated;
        self.loop_target_stack.pop();
        self.loop_scope_base.pop();

        if !body_terminated {
            if let Some(b) = mir.blocks.get_mut(body_end) {
                b.terminator = Terminator::Goto(cond_block);
            }
        }

        exit_block
    }

    fn lower_repeat_expression(
        &mut self,
        repeat_expr: &RepeatExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        // `كرر <count> { ... }` evaluates the count ONCE and runs the body that
        // many times. Both the count and an internal counter live in real
        // locals so a side-effecting count expression is not re-evaluated per
        // iteration and the loop has ordinary `while`-style CFG.
        let (count_op, current_block) =
            self.lower_expression(repeat_expr.count.as_ref(), mir, block);

        let number_type = self.semantic.number_type();

        let count_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(number_type, Mutability::Immutable, None);
        let count_place = Place::local_only(count_local);

        let counter_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(number_type, Mutability::Mutable, None);
        let counter_place = Place::local_only(counter_local);

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::Assign(
                count_place.clone(),
                Rvalue::Use(number_type, count_op),
            ));
            b.push_instruction(Instruction::Assign(
                counter_place.clone(),
                Rvalue::Use(
                    number_type,
                    Operand::Constant(number_type, Constant::Int(0)),
                ),
            ));
        }

        let cond_block = mir.add_block();
        let body_block = mir.add_block();
        let inc_block = mir.add_block();
        let exit_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        let bool_type = self.semantic.boolean_type();
        let cond_local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(bool_type, Mutability::Immutable, None);
        let cond_place = Place::local_only(cond_local);

        if let Some(b) = mir.blocks.get_mut(cond_block) {
            b.push_instruction(Instruction::Assign(
                cond_place.clone(),
                Rvalue::BinaryOp(
                    bool_type,
                    BinaryOp::Lt,
                    Operand::Copy(number_type, counter_place.clone()),
                    Operand::Copy(number_type, count_place.clone()),
                ),
            ));
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(bool_type, cond_place),
                targets: vec![(1, body_block)],
                otherwise: exit_block,
            };
        }

        // `continue` must reach the increment, exactly as in the for-loop
        // lowering; `break` goes straight to the exit block.
        self.loop_target_stack.push((exit_block, inc_block));
        self.loop_scope_base.push(self.scope_locals.len());
        let (_, body_end) = self.lower_block_statement(&repeat_expr.body, mir, body_block);
        let body_terminated = self.last_block_terminated;
        self.loop_target_stack.pop();
        self.loop_scope_base.pop();

        if !body_terminated {
            if let Some(b) = mir.blocks.get_mut(body_end) {
                b.terminator = Terminator::Goto(inc_block);
            }
        }

        if let Some(b) = mir.blocks.get_mut(inc_block) {
            b.push_instruction(Instruction::Assign(
                counter_place.clone(),
                Rvalue::BinaryOp(
                    number_type,
                    BinaryOp::Add,
                    Operand::Copy(number_type, counter_place.clone()),
                    Operand::Constant(number_type, Constant::Int(1)),
                ),
            ));
            b.terminator = Terminator::Goto(cond_block);
        }

        exit_block
    }

    fn lower_for_statement(
        &mut self,
        for_stmt: &ForStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let (start_op, b1) = self.lower_expression(for_stmt.start.as_ref(), mir, block);
        let (end_op, current_block) = self.lower_expression(for_stmt.end.as_ref(), mir, b1);

        let local_id = self.next_local_id;
        self.next_local_id += 1;
        let var_type = self.semantic.number_type();
        mir.add_local(
            var_type,
            Mutability::Mutable,
            Some(for_stmt.variable.value.clone()),
        );
        self.define_var(for_stmt.variable.value.clone(), local_id);

        let place = Place::local_only(local_id);
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::Use(var_type, start_op),
            ));
        }

        let cond_block = mir.add_block();
        let body_block = mir.add_block();
        let inc_block = mir.add_block();
        let exit_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        let cond_op_local = self.next_local_id;
        self.next_local_id += 1;
        let bool_type = self.semantic.boolean_type();
        mir.add_local(bool_type, Mutability::Immutable, None);
        let cond_place = Place::local_only(cond_op_local);

        if let Some(b) = mir.blocks.get_mut(cond_block) {
            b.push_instruction(Instruction::Assign(
                cond_place.clone(),
                Rvalue::BinaryOp(
                    bool_type,
                    BinaryOp::Le,
                    Operand::Copy(var_type, place.clone()),
                    end_op.clone(),
                ),
            ));
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(bool_type, cond_place),
                targets: vec![(1, body_block)],
                otherwise: exit_block,
            };
        }

        // Push loop targets: (break_target, continue_target)
        // continue goes to inc_block (increment), then falls through to cond_block
        self.loop_target_stack.push((exit_block, inc_block));
        self.loop_scope_base.push(self.scope_locals.len());
        let (_, body_end) = self.lower_block_statement(&for_stmt.body, mir, body_block);
        // D2-C1: a body that hard-terminates (e.g. { ... اكسر }) returns its jump
        // target; overwriting that terminator would re-enter the loop body.
        let body_terminated = self.last_block_terminated;
        self.loop_target_stack.pop();
        self.loop_scope_base.pop();

        if !body_terminated {
            if let Some(b) = mir.blocks.get_mut(body_end) {
                b.terminator = Terminator::Goto(inc_block);
            }
        }

        if let Some(b) = mir.blocks.get_mut(inc_block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::BinaryOp(
                    var_type,
                    BinaryOp::Add,
                    Operand::Copy(var_type, place.clone()),
                    Operand::Constant(self.semantic.number_type(), Constant::Int(1)),
                ),
            ));
            b.terminator = Terminator::Goto(cond_block);
        }

        exit_block
    }
    fn lower_c_for_statement(
        &mut self,
        cfor_stmt: &CForStatement,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> BlockId {
        let mut current_block = block;

        // Lower init statement (if any)
        if let Some(init) = &cfor_stmt.init {
            current_block = self.lower_statement(init.as_ref(), mir, current_block);
        }

        // Create blocks for the loop structure
        let cond_block = mir.add_block();
        let body_block = mir.add_block();
        let update_block = mir.add_block();
        let exit_block = mir.add_block();

        // Jump from init to condition
        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        // Lower condition (if any, otherwise unconditional true)
        if let Some(cond) = &cfor_stmt.condition {
            let (cond_op, _) = self.lower_expression(cond.as_ref(), mir, cond_block);
            if let Some(b) = mir.blocks.get_mut(cond_block) {
                b.terminator = Terminator::SwitchInt {
                    discr: cond_op,
                    targets: vec![(1, body_block)],
                    otherwise: exit_block,
                };
            }
        } else {
            // No condition means infinite loop (always go to body)
            if let Some(b) = mir.blocks.get_mut(cond_block) {
                b.terminator = Terminator::Goto(body_block);
            }
        }

        // Lower body
        self.loop_target_stack.push((exit_block, update_block));
        self.loop_scope_base.push(self.scope_locals.len());
        let (_, body_end) = self.lower_block_statement(&cfor_stmt.body, mir, body_block);
        // D2-C1: see lower_while_expression.
        let body_terminated = self.last_block_terminated;
        self.loop_target_stack.pop();
        self.loop_scope_base.pop();

        // Jump from body end to update
        if !body_terminated {
            if let Some(b) = mir.blocks.get_mut(body_end) {
                b.terminator = Terminator::Goto(update_block);
            }
        }

        // Lower update expression (if any)
        if let Some(upd) = &cfor_stmt.update {
            // Lower the update as a consuming expression (discard result)
            let (_, _) = self.lower_consuming_expression(upd.as_ref(), mir, update_block, false);
        }

        // Jump from update back to condition
        if let Some(b) = mir.blocks.get_mut(update_block) {
            b.terminator = Terminator::Goto(cond_block);
        }

        exit_block
    }

    /// True when an index appears anywhere on the store path. Those shapes need
    /// the runtime-mediated element lvalue; plain field paths keep the existing
    /// (proven) lowering.
    fn store_target_contains_index(target: &dyn Expression) -> bool {
        let any = target.as_any();
        if any.downcast_ref::<IndexExpression>().is_some() {
            return true;
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return Self::store_target_contains_index(field.object.as_ref());
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            return prefix.operator == "*"
                && Self::store_target_contains_index(prefix.right.as_ref());
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return Self::store_target_contains_index(deref.expression.as_ref());
        }
        false
    }

    /// The element type of an array-typed slot, looking through references and
    /// raw pointers (`مؤشر<مصفوفة<عدد>>`).
    fn array_element_type_of(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut shahin = self.type_of(ty)?;
        loop {
            match shahin {
                ShahinType::Array(inner, _) => {
                    return Some(self.semantic.shahin_type_to_type_id(&inner));
                }
                ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => shahin = *inner,
                _ => return None,
            }
        }
    }

    /// Resolve an assignment target into a storage identity, materialising the
    /// runtime element accesses it needs. Returns the block to continue in.
    ///
    /// Each element access is a runtime call:
    ///   * the slot of a nested array yields its descriptor (`element_handle`);
    ///   * the slot of an aggregate yields its box, allocated zeroed on demand
    ///     (`element_box`) so `م[i].حقل = v` works for a freshly sized array.
    /// The resulting handle lives in a compiler temporary; `nll` excludes it
    /// from drop scheduling because the container owns the memory.
    fn resolve_store_target(
        &mut self,
        target: &dyn Expression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(BlockId, StoreTarget)> {
        let any = target.as_any();

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let local = self.lookup_var(&ident.value)?;
            let ty = mir.locals.get(local)?.ty;
            return Some((
                block,
                StoreTarget::Place {
                    place: Place::local_only(local),
                    ty,
                    origin: None,
                },
            ));
        }

        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.resolve_through_deref(prefix.right.as_ref(), mir, block);
            }
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return self.resolve_through_deref(deref.expression.as_ref(), mir, block);
        }

        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            let (mut block, base) = self.resolve_store_target(index.left.as_ref(), mir, block)?;
            let (index_op, next) = self.lower_expression(index.index.as_ref(), mir, block);
            block = next;
            let (array, base_ty, container_is_addressable) = match base {
                StoreTarget::Place { place, ty, .. } => (Operand::Copy(ty, place), ty, true),
                StoreTarget::Element {
                    array,
                    index: outer_index,
                    ty,
                    ..
                } => {
                    // The outer slot holds a nested array descriptor. Read the
                    // descriptor out of the slot first; its elements are then
                    // indexed by the current index expression. Nested arrays are
                    // stored unboxed, so the slot word IS the descriptor.
                    let ShahinType::Array(_, _) = self.type_of(ty)? else {
                        return None;
                    };
                    let (handle, next) = self.emit_element_runtime_call(
                        "shahin_array_element_handle",
                        vec![array, outer_index],
                        ty,
                        mir,
                        block,
                    );
                    block = next;
                    // The container is an intermediate handle, not a frame
                    // place: outside the direct-container shadow slice.
                    (handle, ty, false)
                }
            };
            let elem_ty = self.array_element_type_of(base_ty)?;
            return Some((
                block,
                StoreTarget::Element {
                    array,
                    index: index_op,
                    ty: elem_ty,
                    container_is_addressable,
                },
            ));
        }

        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            let (mut block, base) = self.resolve_store_target(field.object.as_ref(), mir, block)?;
            let (place, object_ty, origin) = match base {
                StoreTarget::Place { place, ty, origin } => (place, ty, origin),
                StoreTarget::Element {
                    array,
                    index,
                    ty,
                    container_is_addressable,
                } => {
                    let mut element = self.type_of(ty)?;
                    while let ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) = element {
                        element = *inner;
                    }
                    let ShahinType::Struct(_, _) = &element else {
                        return None;
                    };
                    // A raw pointer element already points at the aggregate;
                    // an aggregate element is stored boxed and materialised.
                    let is_raw_pointer = matches!(
                        self.type_of(ty)?,
                        ShahinType::Pointer(_) | ShahinType::Ref(_, _)
                    );
                    let ptr_ty = self.intern_type(ShahinType::Pointer(Box::new(element)));
                    let symbol = if is_raw_pointer {
                        "shahin_array_element_handle"
                    } else {
                        "shahin_array_element_box"
                    };
                    let producer_block = block;
                    let container_operand = array;
                    let index_operand = index;
                    let (handle, after) = self.emit_element_runtime_call(
                        symbol,
                        vec![container_operand.clone(), index_operand.clone()],
                        ptr_ty,
                        mir,
                        block,
                    );
                    block = after;
                    let local = match &handle {
                        Operand::Copy(_, place) => place.local(),
                        _ => return None,
                    };
                    let origin = ProjectedStoreOrigin {
                        producer_symbol: symbol,
                        container: container_operand,
                        container_is_addressable,
                        index: index_operand,
                        handle_local: local,
                        producer_block,
                        chain_note: None,
                    };
                    (Place::local_only(local), ptr_ty, Some(origin))
                }
            };
            let (field_idx, field_ty) =
                self.struct_field_of_operand_type(object_ty, &field.field.value)?;
            let mut place = place;
            match &mut place {
                Place::Local { projection, .. } => projection.push(Projection::Field(field_idx)),
            }
            return Some((
                block,
                StoreTarget::Place {
                    place,
                    ty: field_ty,
                    origin,
                },
            ));
        }

        None
    }

    /// Resolve a store target written through `*`. A dereferenced place keeps
    /// the pointer operation itself as the final projection; a dereference of
    /// an array ELEMENT (a pointer read out of a container slot) has no
    /// addressable form yet, so it is rejected instead of stored into a copy.
    fn resolve_through_deref(
        &mut self,
        inner: &dyn Expression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(BlockId, StoreTarget)> {
        let (block, target) = self.resolve_store_target(inner, mir, block)?;
        match target {
            StoreTarget::Place {
                mut place,
                ty,
                mut origin,
            } => {
                match &mut place {
                    Place::Local { projection, .. } => projection.push(Projection::Deref),
                }
                // SRP-01 Option A: a dereference folded into an element-handle
                // destination is outside the shadow slice. The record stays
                // (the write must not be silently absent) with an explicit
                // note the shadow reporter surfaces as unavailable.
                if let Some(origin) = origin.as_mut() {
                    origin.chain_note = Some("deref-folded-into-element-destination".to_string());
                }
                let pointee = self.pointee_type_of(ty)?;
                Some((
                    block,
                    StoreTarget::Place {
                        place,
                        ty: pointee,
                        origin,
                    },
                ))
            }
            StoreTarget::Element { .. } => None,
        }
    }

    /// The value type behind a pointer/reference slot, if it has one.
    fn pointee_type_of(&mut self, ty: TypeId) -> Option<TypeId> {
        let shahin = self.type_of(ty)?;
        match shahin {
            ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                Some(self.semantic.shahin_type_to_type_id(&inner))
            }
            _ => None,
        }
    }

    /// Position and type of `name` in a struct-typed slot (references and raw
    /// pointers are looked through; `ة`/`ه` spellings are interchangeable).
    fn struct_field_of_operand_type(&mut self, ty: TypeId, name: &str) -> Option<(u32, TypeId)> {
        let mut shahin = self.type_of(ty)?;
        while let ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) = shahin {
            shahin = *inner;
        }
        let ShahinType::Struct(_, fields) = shahin else {
            return None;
        };
        let idx = fields.iter().position(|(n, _)| n == name).or_else(|| {
            fields
                .iter()
                .position(|(n, _)| n == &name.replace('\u{0647}', "\u{0629}"))
        })?;
        let field_ty = self.semantic.shahin_type_to_type_id(&fields[idx].1);
        Some((idx as u32, field_ty))
    }

    /// Emit a runtime element-lvalue call into a fresh temporary and return its
    /// `Operand::Copy`.
    fn emit_element_runtime_call(
        &mut self,
        symbol: &str,
        args: Vec<Operand>,
        result_ty: TypeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let local = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(result_ty, Mutability::Immutable, None);
        let place = Place::local_only(local);
        let next = mir.add_block();
        if let Some(b) = mir.blocks.get_mut(block) {
            b.push_instruction(Instruction::StorageLive(local));
            b.terminator = Terminator::Call {
                func: Operand::Constant(
                    self.semantic.number_type(),
                    Constant::String(symbol.to_string()),
                ),
                args,
                destination: Some((place.clone(), next)),
                target: next,
                unwind: next,
                return_type: Some(result_ty),
            };
        }
        (Operand::Copy(result_ty, place), next)
    }

    /// P0-a: shapes the generic store path may safely handle. Indexed targets
    /// are lowered before the generic path, so an index anywhere in the path
    /// means the store is not addressable; field paths and dereferences are
    /// addressable only while their root is a variable.
    fn is_direct_store_target(target: &dyn Expression) -> bool {
        let any = target.as_any();
        if any.downcast_ref::<Identifier>().is_some() {
            return true;
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            return prefix.operator == "*" && Self::is_direct_store_target(prefix.right.as_ref());
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return Self::is_direct_store_target(deref.expression.as_ref());
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return Self::is_direct_store_target(field.object.as_ref());
        }
        false
    }

    fn lower_infix_expression(
        &mut self,
        infix: &InfixExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // P0-b: an index anywhere in the target needs the runtime-mediated
        // element lvalue. `م[i] = قيمة` is the container copy-store; a field
        // (`م[i].حقل = …`) or a nested element (`م[i][j] = …`) continues into
        // the slot through a runtime handle instead of writing into a read
        // temporary. This must run before the plain field path below, which
        // would treat `م[i]` as a pointer-typed place and store through an
        // uninitialised handle. The backend keeps the ownership rules of
        // `array_set` (duplicate a string read from a place, box an aggregate
        // element, release the slot it replaces).
        if infix.operator == "=" && Self::store_target_contains_index(infix.left.as_ref()) {
            match self.resolve_store_target(infix.left.as_ref(), mir, block) {
                Some((b1, StoreTarget::Place { place, ty, origin })) => {
                    return self.lower_projected_field_store(
                        place,
                        ty,
                        infix.right.as_ref(),
                        mir,
                        b1,
                        origin,
                    );
                }
                Some((
                    b1,
                    StoreTarget::Element {
                        array,
                        index,
                        ty: _,
                        ..
                    },
                )) => {
                    let (value_op, b2) = self.lower_expression(infix.right.as_ref(), mir, b1);
                    let array_place = match &array {
                        Operand::Copy(_, place) | Operand::Move(_, place) => Some(place.clone()),
                        Operand::Constant(_, _) => None,
                    };
                    mir.element_store_facts
                        .push(crate::mir::MirElementStoreFact {
                            array_place,
                            mutation: crate::mir::MirElementMutation::Set(index.clone()),
                            block: b2,
                        });
                    let next = mir.add_block();
                    if let Some(b) = mir.blocks.get_mut(b2) {
                        b.terminator = Terminator::Call {
                            func: Operand::Constant(
                                self.semantic.number_type(),
                                Constant::String("shahin_array_set".to_string()),
                            ),
                            args: vec![array, index, value_op.clone()],
                            destination: None,
                            target: next,
                            unwind: next,
                            return_type: None,
                        };
                    }
                    return (value_op, next);
                }
                None => {
                    // The semantic phase accepts only shapes this resolver can
                    // lower, so this is a compiler invariant violation: never
                    // fall through to the generic path (a dead-temp store).
                    self.emit_fatal_diagnostic(
                        "إسناد غير مدعوم: تعذّر تخفيض مسار العنصر إلى موقع تخزين".to_string(),
                    );
                }
            }
        }

        // Handle dereference assignment: *pointer = value. The operand may be
        // a whole local (`*ع`) or a field-carried handle (`*س.ع`); both must
        // store through the pointer, never into a temporary read of it.
        if infix.operator == "=" {
            if let Some(deref_expr) = infix.left.as_any().downcast_ref::<DereferenceExpression>() {
                if let Some((dest_place, _)) =
                    self.resolve_lvalue_place(deref_expr.expression.as_ref(), mir)
                {
                    self.record_deref_store_fact(deref_expr.expression.as_ref(), mir, block);
                    let (right_op, b2) = self.lower_expression(infix.right.as_ref(), mir, block);
                    let mut dest_place = dest_place;
                    match &mut dest_place {
                        Place::Local { projection, .. } => projection.push(Projection::Deref),
                    }
                    if let Some(b) = mir.blocks.get_mut(b2) {
                        b.push_instruction(Instruction::Assign(
                            dest_place,
                            Rvalue::Use(self.semantic.number_type(), right_op.clone()),
                        ));
                    }
                    return (right_op, b2);
                }
            }
            // The parser produces `PrefixExpression("*", expr)` for `*expr`
            // (not `DereferenceExpression`), so handle that form identically.
            if let Some(prefix) = infix.left.as_any().downcast_ref::<PrefixExpression>() {
                if prefix.operator == "*" {
                    if let Some((dest_place, _)) =
                        self.resolve_lvalue_place(prefix.right.as_ref(), mir)
                    {
                        self.record_deref_store_fact(prefix.right.as_ref(), mir, block);
                        let (right_op, b2) =
                            self.lower_expression(infix.right.as_ref(), mir, block);
                        let mut dest_place = dest_place;
                        match &mut dest_place {
                            Place::Local { projection, .. } => projection.push(Projection::Deref),
                        }
                        if let Some(b) = mir.blocks.get_mut(b2) {
                            b.push_instruction(Instruction::Assign(
                                dest_place,
                                Rvalue::Use(self.semantic.number_type(), right_op.clone()),
                            ));
                        }
                        return (right_op, b2);
                    }
                }
            }
        }

        // Handle struct field assignment: `obj.field = rhs`. The generic path
        // below lowers the LHS through lower_field_access, which produces a
        // read-only copy of the field into a temporary local — the assigned
        // value would be written into that dead temporary and never stored back
        // into the struct. Instead, emit a direct store into the projected
        // field place of the base local.
        if infix.operator == "=" {
            if let Some(field_access) = infix.left.as_any().downcast_ref::<FieldAccess>() {
                // Nested field path: `خ.د.اسم = rhs`. The identifier-only
                // branch below cannot see a FieldAccess object, so the store
                // would fall through to the generic path, where the LHS lowers
                // to a read-only copy and the value lands in a dead temporary
                // (measured: `خ.د.اسم = "ج"` kept printing `أ`). The recursive
                // resolver walks the chain to the owning base and the exact
                // final field type.
                if field_access
                    .object
                    .as_any()
                    .downcast_ref::<Identifier>()
                    .is_none()
                {
                    if let Some((dest_place, field_ty)) =
                        self.resolve_lvalue_place(infix.left.as_ref(), mir)
                    {
                        if matches!(dest_place.projection().last(), Some(Projection::Field(_))) {
                            self.record_projected_ref_store_fact(&dest_place, mir, block);
                            return self.lower_projected_field_store(
                                dest_place,
                                field_ty,
                                infix.right.as_ref(),
                                mir,
                                block,
                                None,
                            );
                        }
                    }
                }
                if let Some(object_ident) =
                    field_access.object.as_any().downcast_ref::<Identifier>()
                {
                    if let Some(base_local) = self.lookup_var(&object_ident.value) {
                        let struct_name = self
                            .get_struct_name(field_access.object.as_ref(), mir)
                            .unwrap_or_default();
                        // Struct type names are registered under the `ة` form
                        // while the AST carries the lexer-normalized `ه` form.
                        let type_id = self.lookup_by_name(&struct_name).or_else(|| {
                            self.lookup_by_name(&struct_name.replace('\u{0647}', "\u{0629}"))
                        });
                        if let Some(type_id) = type_id {
                            if let Some(ShahinType::Struct(_, fields)) = self.type_of(type_id) {
                                let field_name = &field_access.field.value;
                                let field_idx = fields
                                    .iter()
                                    .position(|(n, _)| n == field_name)
                                    .or_else(|| {
                                        fields.iter().position(|(n, _)| {
                                            n == &field_name.replace('\u{0647}', "\u{0629}")
                                        })
                                    });
                                if let Some(field_idx) = field_idx {
                                    let field_ty = self.intern_type(fields[field_idx].1.clone());
                                    let field_place = Place::Local {
                                        local: base_local,
                                        projection: vec![Projection::Field(field_idx as u32)],
                                    };
                                    self.record_projected_ref_store_fact(&field_place, mir, block);
                                    return self.lower_projected_field_store(
                                        field_place,
                                        field_ty,
                                        infix.right.as_ref(),
                                        mir,
                                        block,
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // P0-a: `=` must name a place. Indexed stores are lowered above when
        // the base is an array; any other target shape reaching this point
        // would be written into a temporary read of the target and silently
        // lost, so fail closed (and stay failed under `--force`).
        if infix.operator == "=" && !Self::is_direct_store_target(infix.left.as_ref()) {
            self.emit_fatal_diagnostic(
                "إسناد غير مدعوم: هدف الإسناد ليس موقع تخزين والتخفيض كان سيكتب في نسخة مؤقتة"
                    .to_string(),
            );
        }

        let (left_op, b1) = self.lower_expression(infix.left.as_ref(), mir, block);
        let rhs_move_record_start = mir.move_records.len();
        let first_rhs_temp = self.next_local_id;
        // `AO-LEGACY-OPTION-CTOR-IFLET-01` (assignment host): the destination
        // binding's declared type is the only declared-type source for a
        // right-hand side that carries no annotation of its own (`ر = فشل("…")`).
        // Publish it for exactly the duration of the right-hand side.
        if infix.operator == "=" {
            if let Operand::Copy(_, place) | Operand::Move(_, place) = &left_op {
                if place.is_simple() {
                    self.assign_type_hint = mir
                        .locals
                        .get(place.local())
                        .and_then(|decl| self.type_of(decl.ty))
                        .filter(|ty| self.builtin_enum_instance_name_of(ty).is_some());
                }
            }
        }
        let (right_op, b2) = if infix.operator == "=" {
            // Assignment is a transfer host when the Path-B authority recorded
            // a MoveFact. Preserve that fact through the carrier; plain reads
            // remain copies when no canonical transfer was recorded.
            self.lower_consuming_expression(infix.right.as_ref(), mir, b1, false)
        } else {
            self.lower_expression(infix.right.as_ref(), mir, b1)
        };
        self.assign_type_hint = None;

        // Handle assignment separately
        if infix.operator == "=" {
            if let Operand::Copy(_, dest_place) | Operand::Move(_, dest_place) = left_op {
                let local_id = dest_place.local();
                // A whole-local destination (a re-bound binding) takes the value
                // the right-hand side materialised. When that value sits in an
                // unnamed owning temporary (a field read, a call result, a fresh
                // allocation), the temporary is dead after the store: retire its
                // scope-exit drop so it cannot free what the binding now owns.
                // Projected destinations are handled by their own lowering (the
                // struct-field store above consumes its own temporary); a copy-in
                // container store there keeps the temporary as the owner.
                if dest_place.projection().is_empty() {
                    self.consume_anonymous_owned_temp(&right_op, local_id, first_rhs_temp, mir);
                }
                let should_drop =
                    self.needs_drop(local_id, mir) && !self.moved_locals.contains(&local_id);

                // Special handling: if RHS is a reference (from &x), we need to
                // update the variable mapping to use the ref_local instead of the original
                // Check if right_op is a reference type by checking the actual type
                let is_ref = if let Operand::Copy(_, src_place) = &right_op {
                    let src_local_id = src_place.local();
                    if src_local_id < mir.locals.len() {
                        let type_id = mir.locals[src_local_id].ty;
                        if let Some(shahin_type) = self.type_of(type_id) {
                            matches!(shahin_type, ShahinType::Ref(_, _))
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                let destination_is_ref = mir
                    .locals
                    .get(local_id)
                    .and_then(|decl| self.type_of(decl.ty))
                    .is_some_and(|ty| matches!(ty, ShahinType::Ref(_, _)));

                if is_ref && !destination_is_ref {
                    // The right_op contains a ref_local - update the variable mapping
                    // so that subsequent uses of the target variable use the ref_local
                    if let Operand::Copy(_, src_place) = &right_op {
                        let ref_local_id = src_place.local();
                        // Update the mapping: find the target variable name and remap it
                        // We need to search the scopes to find which variable has local_id
                        for scope in self.var_map_stack.iter_mut().rev() {
                            for (name, &id) in scope.iter() {
                                if id == local_id {
                                    scope.insert(name.clone(), ref_local_id);
                                    break;
                                }
                            }
                        }
                    }
                }

                if let Some(b) = mir.blocks.get_mut(b2) {
                    // Before assigning, drop the old value if it exists and wasn't moved
                    if should_drop {
                        if let Operand::Move(_, moved_place) = &right_op {
                            let insert_at = b.instructions.len();
                            if let Some(record) = mir.move_records[rhs_move_record_start..]
                                .iter_mut()
                                .rev()
                                .find(|record| {
                                    record.place == *moved_place
                                        && record.location.block == b2
                                        && record.location.statement == insert_at
                                        && record.fact.is_some()
                                })
                            {
                                record.location.statement += 1;
                            }
                        }
                        b.push_instruction(Instruction::Drop(
                            dest_place.clone(),
                            crate::mir::DROP_ID_UNASSIGNED,
                        ));
                    }

                    // The RHS has already been lowered, including any canonical
                    // Borrow instruction and its BorrowData record. Assignment
                    // transfers that materialized reference value into the
                    // destination; it must not synthesize a second Borrow for
                    // the same source fact.
                    let dest_ty = if local_id < mir.locals.len() {
                        mir.locals[local_id].ty
                    } else {
                        self.semantic.number_type()
                    };
                    b.push_instruction(Instruction::Assign(
                        dest_place.clone(),
                        Rvalue::Use(dest_ty, right_op.clone()),
                    ));
                }
                // The variable is now "not moved" (it has been re-bound)
                self.moved_locals.remove(&local_id);
                self.definitely_moved_locals.remove(&local_id);
                return (right_op, b2);
            }
        }

        let op = match infix.operator.as_str() {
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
            "&" | "&&" | "و" => BinaryOp::And,
            "|" | "||" | "او" | "أو" => BinaryOp::Or,
            "^" => BinaryOp::Xor,
            "<<" => BinaryOp::Shl,
            ">>" => BinaryOp::Shr,
            _ => BinaryOp::Add,
        };

        let local_id = self.next_local_id;
        self.next_local_id += 1;
        // AO-POST-AUDIT-05 (D1): the infix result carries the operator's own
        // semantic result type. Comparisons produce منطقي (Boolean → i1);
        // arithmetic, bitwise and shift operators produce عدد (Number → i64).
        // Before this, every operator was hardcoded to Number, so a comparison
        // result was an i64 that then had to be widened back to i1 at a Boolean
        // sink (an illegal `zext i1 -> i64` immediately followed by `ret i1`).
        // AO-P2-S2-TEXT-DEFECT-01: text concatenation (`نص + نص`) yields a text
        // result local. Previously every arithmetic Add result was typed as
        // Number (i64), so a stored `i8*` was later loaded as `i64` and nested
        // concatenation fell into numeric add. Keep non-string Add as Number.
        let is_text_concat = op == BinaryOp::Add
            && matches!(
                self.operand_shahin_type(&left_op),
                Some(ShahinType::Str)
            )
            && matches!(
                self.operand_shahin_type(&right_op),
                Some(ShahinType::Str)
            );
        let var_type = match op {
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => self.semantic.boolean_type(),
            BinaryOp::Add if is_text_concat => self.semantic.string_type(),
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Mod
            | BinaryOp::And
            | BinaryOp::Or
            | BinaryOp::Xor
            | BinaryOp::Shl
            | BinaryOp::Shr => self.semantic.number_type(),
        };
        mir.add_local(var_type, Mutability::Immutable, None);

        let place = Place::local_only(local_id);
        let instruction = Instruction::Assign(
            place.clone(),
            Rvalue::BinaryOp(var_type, op, left_op, right_op),
        );

        if let Some(b) = mir.blocks.get_mut(b2) {
            b.push_instruction(instruction);
        }

        (Operand::Copy(var_type, place), b2)
    }

    fn lower_call_expression(
        &mut self,
        call: &CallExpression,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // D3-A: take (consume) the binding destination hint, so nested calls inside
        // the argument list cannot inherit it.
        let mut dest_hint = self.call_dest_hint.take();
        // Extract function name directly from the AST instead of lowering as an expression.
        // This prevents the function identifier from being allocated as a local register (%0),
        // which would cause the IR to emit "@w__0" instead of the real function name.
        use crate::name_sanitizer::NameSanitizer;

        // First check if the function identifier refers to a local variable
        // If so, we need to load the function pointer from that variable (e.g., closure calls)
        // Check if function is a local variable that holds a closure
        // If so, we need to get the closure name and call it directly
        let closure_info = if let Some(ident) = call
            .function
            .as_any()
            .downcast_ref::<crate::ast::Identifier>()
        {
            self.closure_var_map.get(&ident.value).cloned()
        } else {
            None
        };

        // `AO-LEGACY-OPTION-CTOR-IFLET-01`: `نجاح(ق)` / `فشل(خ)` are the builtin
        // Result constructors (the legacy analyzer already types them that way).
        // Without this arm they fell through to the ordinary call path, looked
        // up as user functions and rejected the whole program; DEBT-E2E-08 was
        // the measured half of that (the arena route had this arm, legacy did
        // not). A user function with the same name still wins.
        if closure_info.is_none() {
            if let Some(ident) = call
                .function
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
            {
                let result_ctor = match ident.value.as_str() {
                    "نجاح" => Some((0usize, 0i64)),
                    "فشل" => Some((1usize, 1i64)),
                    _ => None,
                };
                if let Some((first_slot, discriminant)) = result_ctor {
                    let ir_name = NameSanitizer::sanitize(&ident.value);
                    let shadowed = self.function_return_types.contains_key(&ident.value)
                        || self.function_return_types.contains_key(&ir_name);
                    if !shadowed {
                        return self.lower_builtin_result_ctor(
                            first_slot,
                            discriminant,
                            &call.arguments,
                            dest_hint.take(),
                            mir,
                            block,
                        );
                    }
                }
            }
        }

        if let Some((fn_name, cap_names)) = closure_info {
            // This is a closure call - use the closure function name directly
            let func_op = Operand::Constant(
                self.semantic.number_type(),
                Constant::String(fn_name.clone()),
            );
            let mut current_block = block;
            let mut args = Vec::new();

            // أولاً: تمرير المتغيرات الملتقطة كمعاملات إضافية
            // Borrow/MutBorrow → يمرر reference (مؤشر) عبر إنشاء تعليمة Borrow
            // Move → يمرر القيمة بنقل الملكية (Operand::Move)
            for (cap_name, cap_mode) in &cap_names {
                if let Some(current_scope) = self.var_map_stack.last() {
                    if let Some(&local_id) = current_scope.get(cap_name) {
                        let place = Place::local_only(local_id);
                        match cap_mode {
                            CaptureMode::Move => {
                                let move_ty = if local_id < mir.locals.len() {
                                    mir.locals[local_id].ty
                                } else {
                                    self.semantic.number_type()
                                };
                                args.push(Operand::Move(move_ty, place));
                            }
                            _ => {
                                // إنشاء متغير محلي للمرجع
                                let ref_local = self.next_local_id;
                                self.next_local_id += 1;
                                let inner_type = if local_id < mir.locals.len() {
                                    self.type_of(mir.locals[local_id].ty)
                                        .unwrap_or(ShahinType::Number)
                                } else {
                                    ShahinType::Number
                                };
                                let ref_type =
                                    self.intern_type(ShahinType::Pointer(Box::new(inner_type)));
                                mir.add_local(
                                    ref_type,
                                    Mutability::Immutable,
                                    Some(format!("ref_{}", cap_name)),
                                );

                                // إنشاء كتلة جديدة لتعليمة الـ Borrow
                                let borrow_block = mir.add_block();
                                let borrow_kind = match cap_mode {
                                    CaptureMode::MutBorrow => BorrowKind::Mutable,
                                    _ => BorrowKind::Shared,
                                };
                                mir.blocks[borrow_block]
                                    .instructions
                                    .push(Instruction::Assign(
                                        Place::local_only(ref_local),
                                        Rvalue::Borrow(ref_type, borrow_kind, place.clone()),
                                    ));

                                // ربط الكتلة السابقة → borrow_block
                                if let Some(b) = mir.blocks.get_mut(current_block) {
                                    // إذا كان الـ terminator موجوداً، نضيف الكتلة الجديدة كهدف Goto
                                    b.terminator = Terminator::Goto(borrow_block);
                                }

                                // كتلة ما بعد الـ Borrow (للاستمرار)
                                let after_borrow = mir.add_block();
                                mir.blocks[borrow_block].terminator =
                                    Terminator::Goto(after_borrow);
                                current_block = after_borrow;

                                args.push(Operand::Copy(ref_type, Place::local_only(ref_local)));
                            }
                        }
                    } else {
                    }
                }
            }

            // ثانياً: تمرير المعاملات الصريحة للـ closure
            for arg_expr in &call.arguments {
                let (arg_op, next_block) =
                    self.lower_expression(arg_expr.as_ref(), mir, current_block);
                args.push(arg_op);
                current_block = next_block;
            }

            let local_id = self.next_local_id;
            self.next_local_id += 1;

            // Try to find the return type from function_return_types instead of hardcoding Number
            let ret_shahin_ty = if let Some(rt) = self.function_return_types.get(&fn_name) {
                self.specialize_type(rt.clone(), &std::collections::HashMap::new())
            } else {
                ShahinType::Number
            };

            let var_type = self.intern_type(ret_shahin_ty);
            mir.add_local(var_type, Mutability::Immutable, None);
            let dest = Place::local_only(local_id);
            let map_block = mir.add_block();
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: Some((dest.clone(), map_block)),
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }
            return (Operand::Copy(var_type, dest), map_block);
        }

        // Check if function is a local variable (but not a closure)
        let is_local_var = if let Some(ident) = call
            .function
            .as_any()
            .downcast_ref::<crate::ast::Identifier>()
        {
            self.lookup_var(&ident.value).is_some()
        } else {
            false
        };

        if is_local_var {
            // For local variables, lower the expression to get the function pointer
            // This will handle both direct function calls and closure calls
            let (func_op, current_block) =
                self.lower_expression(call.function.as_ref(), mir, block);
            let mut args = Vec::new();
            let mut call_arg_fact_ids = Vec::new();
            let mut cb = current_block;
            for arg_expr in &call.arguments {
                let record_start = mir.move_records.len();
                let (arg_op, next_block) =
                    self.lower_consuming_expression(arg_expr.as_ref(), mir, cb, false);
                if let Some(fact) = Self::call_argument_move_fact_since(mir, record_start, &arg_op)
                {
                    call_arg_fact_ids.push(fact);
                }
                args.push(arg_op);
                cb = next_block;
            }
            let local_id = self.next_local_id;
            self.next_local_id += 1;

            // Try to look up the return type for this local variable (if it's a function pointer)
            let ret_shahin_ty = ShahinType::Number;
            // In a better implementation, we'd check the type of the local variable to see its return type

            let var_type = self.intern_type(ret_shahin_ty);
            mir.add_local(var_type, Mutability::Immutable, None);
            let dest = Place::local_only(local_id);
            let map_block = mir.add_block();
            let call_statement = mir
                .blocks
                .get(cb)
                .map(|b| b.instructions.len() + 1)
                .unwrap_or(0);
            Self::reanchor_call_argument_moves(mir, cb, &call_arg_fact_ids, call_statement);
            if let Some(b) = mir.blocks.get_mut(cb) {
                b.push_instruction(Instruction::StorageLive(local_id));
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: Some((dest.clone(), map_block)),
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }
            return (Operand::Copy(var_type, dest), map_block);
        }

        let mut func_name = if let Some(ident) = call
            .function
            .as_any()
            .downcast_ref::<crate::ast::Identifier>()
        {
            let name = &ident.value;
            // Map Arabic function names to their C runtime equivalents
            let ir_name = self
                .semantic
                .pool()
                .lookup(name)
                .and_then(|sid| self.semantic.c_symbol_for(sid))
                .map(|cs| self.semantic.pool().get(cs).to_string())
                .unwrap_or_else(|| get_c_runtime_name(name));
            ir_name
        } else {
            // Fallback: lower the expression and use the result
            let (func_op, current_block) =
                self.lower_expression(call.function.as_ref(), mir, block);
            let mut args = Vec::new();
            let mut call_arg_fact_ids = Vec::new();
            let mut cb = current_block;
            for arg_expr in &call.arguments {
                let record_start = mir.move_records.len();
                let (arg_op, next_block) =
                    self.lower_consuming_expression(arg_expr.as_ref(), mir, cb, false);
                if let Some(fact) = Self::call_argument_move_fact_since(mir, record_start, &arg_op)
                {
                    call_arg_fact_ids.push(fact);
                }
                args.push(arg_op);
                cb = next_block;
            }
            let local_id = self.next_local_id;
            self.next_local_id += 1;
            let ret_shahin_ty = ShahinType::Number;
            // Fallback lookup
            let var_type = self.intern_type(ret_shahin_ty);
            mir.add_local(var_type, Mutability::Immutable, None);
            let dest = Place::local_only(local_id);
            let map_block = mir.add_block();
            let call_statement = mir
                .blocks
                .get(cb)
                .map(|b| b.instructions.len() + 1)
                .unwrap_or(0);
            Self::reanchor_call_argument_moves(mir, cb, &call_arg_fact_ids, call_statement);
            if let Some(b) = mir.blocks.get_mut(cb) {
                b.push_instruction(Instruction::StorageLive(local_id));
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: Some((dest.clone(), map_block)),
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }
            return (Operand::Copy(var_type, dest), map_block);
        };

        // Check if this is a generic function call and if so, use the specialized name
        // We need to infer concrete types from the arguments
        let original_name = if let Some(ident) = call
            .function
            .as_any()
            .downcast_ref::<crate::ast::Identifier>()
        {
            ident.value.clone()
        } else {
            String::new()
        };

        // Sanitize the name for lookup
        let sanitized_name = NameSanitizer::sanitize(&original_name);

        // Trait free-call dispatch is finalized after argument lowering, when
        // the actual MIR operand carries the authoritative concrete TypeId.

        // For generic functions, we need to collect concrete types in order
        let mut concrete_types: Vec<ShahinType> = Vec::new();
        let mut concrete_type_strings: Vec<String> = Vec::new();

        if self.generic_functions.contains_key(&original_name)
            || self.generic_functions.contains_key(&sanitized_name)
        {
            // This is a generic function - infer concrete types from arguments
            // Collect types in order of the function's type_params (not arguments),
            // since multiple arguments may share the same type parameter.

            // Clone necessary data from the generic function template to avoid
            // borrowing self while also using other self methods below
            let (type_param_names, param_types): (Vec<String>, Vec<Option<String>>) = {
                let gen_func = self
                    .generic_functions
                    .get(&original_name)
                    .or_else(|| self.generic_functions.get(&sanitized_name));
                if let Some(gf) = gen_func {
                    let tpn = gf
                        .type_params
                        .iter()
                        .map(|tp| tp.name.value.clone())
                        .collect();
                    let pt = gf
                        .parameters
                        .iter()
                        .map(|p| p.param_type.as_ref().map(|id| id.value.clone()))
                        .collect();
                    (tpn, pt)
                } else {
                    (Vec::new(), Vec::new())
                }
            };

            if !type_param_names.is_empty() {
                // Step 1: Infer concrete types for each argument
                let mut arg_types: Vec<ShahinType> = Vec::new();
                for arg_expr in &call.arguments {
                    let arg_type_id = self.infer_type_from_expression(arg_expr.as_ref(), mir);
                    if let Some(shahin_type) = self.type_of(arg_type_id) {
                        arg_types.push(shahin_type.clone());
                    }
                }

                // Step 2: Map type param names -> concrete types from function parameters
                let mut param_type_map: HashMap<String, ShahinType> = HashMap::new();
                for (i, param_type_name) in param_types.iter().enumerate() {
                    if let Some(ref type_name) = param_type_name {
                        if i < arg_types.len() {
                            // Check if this parameter type is a type parameter name
                            if type_param_names.iter().any(|tpn| tpn == type_name) {
                                param_type_map.insert(type_name.clone(), arg_types[i].clone());
                            }
                        }
                    }
                }

                // Step 3: For each type parameter (in order), get the concrete type
                for tp_name in &type_param_names {
                    if let Some(concrete) = param_type_map.get(tp_name) {
                        concrete_types.push(concrete.clone());
                        let innermost = extract_innermost_type(concrete);
                        let type_str = match innermost {
                            ShahinType::Number => "x64ax639x62f".to_string(),
                            ShahinType::Float => "x639xx648x62f".to_string(),
                            ShahinType::Boolean => "x645x644x".to_string(),
                            ShahinType::Str => "x646x635x625".to_string(),
                            _ => NameSanitizer::sanitize(&innermost.string()).replace("w_", ""),
                        };
                        concrete_type_strings.push(type_str);
                    }
                }

                // Build the specialized function name
                if !concrete_type_strings.is_empty() {
                    func_name = sanitized_name.clone();
                    for ts in &concrete_type_strings {
                        func_name.push_str("__");
                        func_name.push_str(ts);
                    }
                }
            }
        }

        // Look up the function's return type from our map
        // For generic functions, the specialized name may not be in the map,
        // so we need to infer the return type from the generic function definition
        //
        // IMPORTANT: Even when we find a direct match, the return type might have
        // unresolved generic type parameters (showing as Unknown). We need to set up
        // the type_mapping first, then call specialize_type to properly substitute
        // them with concrete types.

        // IMPORTANT: The concrete_types variable is already populated from call arguments above.
        // We need to set up type_mapping BEFORE calling specialize_type so it can resolve
        // the generic type parameters in the return type.

        // Set up type_mapping for specialize_type using the concrete types from arguments
        self.type_mapping.clear();
        for (i, ct) in concrete_types.iter().enumerate() {
            self.type_mapping.insert(i, ct.clone());
        }

        // AO-LEGACY-GENERIC-CALL-RETURN-TYPE-01: a generic function returning
        // a builtin `خيار<…>` / `نتيجه<…>` produces the canonical aggregate.
        // The ladder below only knows named struct instances, so without this
        // the destination was typed `Number` against an aggregate definition.
        let generic_builtin_return = if concrete_types.is_empty() {
            None
        } else {
            self.generic_functions
                .get(&original_name)
                .or_else(|| self.generic_functions.get(&sanitized_name))
                .and_then(|gen_func| {
                    let ret_id = gen_func.return_type.as_ref()?;
                    let type_param_names: Vec<String> = gen_func
                        .type_params
                        .iter()
                        .map(|tp| tp.name.value.clone())
                        .collect();
                    self.specialized_builtin_enum_return(
                        &ret_id.value,
                        &type_param_names,
                        &concrete_types,
                    )
                })
        };

        let inferred_return_type = if let Some(builtin_ret) = generic_builtin_return {
            builtin_ret
        } else if let Some(rt) = self.function_return_types.get(&func_name) {
            // Now specialize the return type to resolve any generic parameters
            self.specialize_type(rt.clone(), &std::collections::HashMap::new())
        } else {
            // Try to find the return type by looking at the base function name
            // Strip any type suffixes to get the base name
            let base_name = func_name
                .split("__")
                .next()
                .unwrap_or(&func_name)
                .to_string();
            if let Some(rt) = self.function_return_types.get(&base_name) {
                // Found base function - we need to specialize it
                // Only use directly if not a generic function
                let is_generic = self.generic_functions.contains_key(&original_name)
                    || self.generic_functions.contains_key(&sanitized_name);
                if !is_generic {
                    rt.clone()
                } else {
                    // This is a generic function - need to specialize
                    // Fall through to the generic handling below
                    ShahinType::Number
                }
            } else if let Some(gen_func) = self.generic_functions.get(&original_name) {
                // This is a generic function - get return type from the AST
                // The return type will be specialized based on the concrete types
                if let Some(ref ret_id) = gen_func.return_type {
                    // Get the RAW return type name from the AST identifier
                    // This gives us the unsubstituted type like "زوج<ب, ا>"
                    let raw_ret_type_name = ret_id.value.clone();

                    // Now specialize the return type using the concrete types
                    // Get the type parameter names from the function definition
                    let type_param_names: Vec<String> = gen_func
                        .type_params
                        .iter()
                        .map(|tp| tp.name.value.clone())
                        .collect();

                    // Build a mapping from type parameter names to concrete types
                    // The order matters: first type param -> first concrete type, etc.
                    for (i, _param_name) in type_param_names.iter().enumerate() {
                        if i < concrete_types.len() {
                            // Set the type mapping for this parameter
                            // Use both ID-based and name-based mapping for reliability
                            self.type_mapping.insert(i, concrete_types[i].clone());
                        }
                    }

                    // Now we need to find the correct instantiated struct type
                    // The return type "زوج<ب, ا>" should map to an instantiated struct with concrete types
                    // Let's try to find it in instantiated_struct_types by building the expected name

                    // Extract struct name from the RAW return type name
                    let ret_type_name = raw_ret_type_name.clone();

                    // First, try to find the instantiated struct by checking all keys
                    // We need to find the one where the field types match after substitution
                    let base_struct_name = ret_type_name
                        .split('<')
                        .next()
                        .unwrap_or(&ret_type_name)
                        .trim()
                        .to_string();

                    // Build the expected field types based on the function's concrete types
                    // For "زوج<ب, ا>": field 0 uses type param "ب" = function param 1 = Str, field 1 uses type param "ا" = function param 0 = Number
                    let expected_fields: Vec<ShahinType> = if ret_type_name.contains('<') {
                        let args_start = ret_type_name.find('<').expect(
                            "[ICE-026] INV-M3 violated: '<' not found in generic return type",
                        ) + 1;
                        let args_end = ret_type_name.rfind('>').expect(
                            "[ICE-026] INV-M3 violated: '>' not found in generic return type",
                        );
                        let type_args: Vec<&str> = ret_type_name[args_start..args_end]
                            .split(',')
                            .map(|s| s.trim())
                            .collect();
                        let num_args = type_args.len();

                        // Map each type arg to the corresponding function param
                        let mut mapped = Vec::new();
                        for type_arg in type_args {
                            // Find which function param this type arg corresponds to
                            for (param_idx, param_name) in type_param_names.iter().enumerate() {
                                if *param_name == type_arg {
                                    if param_idx < concrete_types.len() {
                                        mapped.push(concrete_types[param_idx].clone());
                                        break;
                                    }
                                }
                            }
                        }
                        // Fallback: if we haven't mapped all args, use position-based mapping
                        while mapped.len() < num_args && mapped.len() < concrete_types.len() {
                            mapped.push(concrete_types[mapped.len()].clone());
                        }
                        mapped
                    } else {
                        Vec::new()
                    };

                    // The return type is "زوج<ب, ا>" - we need to use the ORDER from the return type,
                    // not from the function parameters. The struct instantiation preserves the order
                    // from how it appears in the type specification.
                    //
                    // So for "زوج<ب, ا>":
                    // - First type arg is "ب" which maps to function param "ب" = Str
                    // - Second type arg is "ا" which maps to function param "ا" = Number
                    // - So the instantiated key should be "زوج<نص, عدد>"

                    let type_to_arabic = |t: &ShahinType| -> &str {
                        match t {
                            ShahinType::Number => "عدد",
                            ShahinType::Str => "نص",
                            ShahinType::Float => "عشري",
                            ShahinType::Boolean => "منطقي",
                            _ => "غير معروف",
                        }
                    };

                    // Parse the type args from the return type string (e.g., "ب, ا" from "زوج<ب, ا>")
                    let type_arg_order: Vec<&str> = if ret_type_name.contains('<') {
                        let args_start = ret_type_name.find('<').expect(
                            "[ICE-026] INV-M3 violated: '<' not found in generic return type",
                        ) + 1;
                        let args_end = ret_type_name.rfind('>').expect(
                            "[ICE-026] INV-M3 violated: '>' not found in generic return type",
                        );
                        ret_type_name[args_start..args_end]
                            .split(',')
                            .map(|s| s.trim())
                            .collect()
                    } else {
                        Vec::new()
                    };

                    // Now map each type arg to the concrete type
                    let mut ordered_concrete: Vec<&str> = Vec::new();
                    for type_arg in &type_arg_order {
                        // Find which function param this corresponds to
                        for (param_idx, param_name) in type_param_names.iter().enumerate() {
                            if *param_name == *type_arg {
                                if param_idx < concrete_types.len() {
                                    ordered_concrete
                                        .push(type_to_arabic(&concrete_types[param_idx]));
                                    break;
                                }
                            }
                        }
                    }

                    // Build expected key from the ordered types
                    let expected_key =
                        format!("{}<{}>", base_struct_name, ordered_concrete.join(", "));

                    // Debug: print all keys in instantiated_struct_types
                    if self.instantiated_struct_types.is_empty() {
                        eprintln!("WARNING: instantiated_struct_types is EMPTY!");
                    }
                    for key in self.instantiated_struct_types.keys() {
                        eprintln!("  - {}", key);
                    }

                    // Try direct lookup first
                    // Initialize with a default type - will be replaced if we find a match
                    let mut ret_type = ShahinType::Number;
                    if let Some(inst_type) = self.instantiated_struct_types.get(&expected_key) {
                        ret_type = inst_type.clone();
                    } else {
                        // Try without normalization
                        let expected_key_normalized = expected_key.replace('\u{0647}', "\u{0629}");
                        if let Some(inst_type) =
                            self.instantiated_struct_types.get(&expected_key_normalized)
                        {
                            ret_type = inst_type.clone();
                        } else {
                            // Fall back to field matching
                            for (inst_name, inst_type) in &self.instantiated_struct_types {
                                if inst_name.starts_with(&base_struct_name) {
                                    if let ShahinType::Struct(_, inst_fields) = inst_type {
                                        // Check if field count matches
                                        if inst_fields.len() == expected_fields.len() {
                                            // Check if field types match
                                            let mut all_match = true;
                                            for ((_, inst_field_type), expected_type) in
                                                inst_fields.iter().zip(expected_fields.iter())
                                            {
                                                if !self.types_match(inst_field_type, expected_type)
                                                {
                                                    all_match = false;
                                                    break;
                                                }
                                            }
                                            if all_match {
                                                ret_type = inst_type.clone();
                                                break;
                                            }
                                        }
                                    }
                                }
                            }

                            // If still not found, try fuzzy/template lookup
                            if matches!(&ret_type, ShahinType::Number) {
                                // Find a template with T* placeholders
                                for (inst_name, inst_type) in &self.instantiated_struct_types {
                                    if inst_name.starts_with(&base_struct_name)
                                        && inst_name.contains('T')
                                    {
                                        if let ShahinType::Struct(_, template_fields) = inst_type {
                                            // Instead of manual substitution, let's use the type_mapping that was already set up
                                            // The type_mapping should have: 0 -> Number (for 'ا'), 1 -> Str (for 'ب')
                                            // But we need to handle the case where the IDs are different

                                            // First, set up the type_mapping with position-based IDs
                                            // type_param_names = ["ا", "ب"], concrete_types = [Number, Str]
                                            // So we need to map: TypeVar(0) -> Number, TypeVar(1) -> Str
                                            for (i, _param_name) in
                                                type_param_names.iter().enumerate()
                                            {
                                                if i < concrete_types.len() {
                                                    // Map by position in the type param list
                                                    // Use the function's type var IDs
                                                    // We need to find what TypeVar ID corresponds to each param
                                                    // From the debug: function has TypeVar(2) for "ا" and TypeVar(3) for "ب"
                                                    // But we can't easily know that here

                                                    // Instead, let's use a different approach: create a specialized struct
                                                    // by using the existing struct type with proper field substitution
                                                    // The key is that the return type should use the CONCRETE types in the right order

                                                    // For now, let's directly create the struct with concrete types based on the return type order
                                                    // Return type is "زوج<ب, ا>" - first field "اول" gets type "ب", second field "ثاني" gets type "ا"
                                                }
                                            }

                                            // Direct approach: build concrete fields from expected_fields
                                            // expected_fields already has the correct concrete types in the right order
                                            let specialized_fields: Vec<(String, ShahinType)> =
                                                template_fields
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(i, (name, _template_type))| {
                                                        if i < expected_fields.len() {
                                                            (
                                                                name.clone(),
                                                                expected_fields[i].clone(),
                                                            )
                                                        } else {
                                                            (name.clone(), ShahinType::Number)
                                                        }
                                                    })
                                                    .collect();

                                            // Create the specialized struct type
                                            ret_type = ShahinType::Struct(
                                                expected_key.clone(),
                                                specialized_fields,
                                            );

                                            // Cache it for future lookups
                                            self.instantiated_struct_types
                                                .insert(expected_key.clone(), ret_type.clone());

                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Clear the type mapping after use
                    self.type_mapping.clear();

                    ret_type
                } else {
                    ShahinType::Number
                }
            } else {
                // M1-ABI-AUTHORITY / A.2: before reaching for any fallback, ask
                // the single canonical authority — the SemanticArena function
                // registry. Builtins such as `اطبع_عدد` are never declared in
                // the AST, so they are absent from `function_return_types`, yet
                // the registry knows their real signature. Without this the
                // call site guessed Number and disagreed with the void
                // definition, producing `call i64` against `define void`.
                // The symbol must come from the SemanticArena's own pool: the
                // AST lowering pool is a different symbol space, so looking the
                // name up there would always miss. The registry may hold the
                // function under the source name or a sanitised alias, so try
                // the name forms this lowering already tracks.
                let mut registry_ret = None;
                for candidate in [
                    original_name.as_str(),
                    sanitized_name.as_str(),
                    func_name.as_str(),
                ] {
                    if let Some(ret) = self
                        .semantic
                        .pool()
                        .lookup(candidate)
                        .and_then(|sym| {
                            self.semantic
                                .lookup_function_id(sym)
                                .map(|sig| sig.return_type)
                        })
                        .and_then(|tid| self.semantic.type_id_to_shahin_type_opt(tid))
                    {
                        registry_ret = Some(ret);
                        break;
                    }
                }
                match registry_ret {
                    Some(rt) => rt,
                    None => {
                        // M1-ABI-AUTHORITY / A.2: builtin signatures are declared
                        // in the builtin registry, which is the existing
                        // authority for them. Builtins never appear as AST
                        // declarations, so they are absent from
                        // `function_return_types`; guessing Number here made
                        // `call i64` disagree with `define void`.
                        match crate::builtin_registry::builtin_return_type_name(&original_name) {
                            "void" => ShahinType::Void,
                            "number" => ShahinType::Number,
                            "float" => ShahinType::Float,
                            "boolean" => ShahinType::Boolean,
                            "string" => ShahinType::Str,
                            "char" => ShahinType::Char,
                            "array<number>" => {
                                ShahinType::Array(Box::new(ShahinType::Number), None)
                            }
                            "array<string>" => ShahinType::Array(Box::new(ShahinType::Str), None),
                            // Allocator entry points (`حجز`): the result is an
                            // opaque raw address (spec 04_ownership.md §3.6),
                            // matching `declare i8* @shahin_malloc(i64)`.
                            "pointer" => ShahinType::Pointer(Box::new(ShahinType::Byte)),
                            _ => ShahinType::Number,
                        }
                    }
                }
            }
        };

        let mut return_type = inferred_return_type;

        let mut func_op = Operand::Constant(
            self.semantic.number_type(),
            Constant::String(func_name.clone()),
        );

        let mut current_block = block;
        let mut args = Vec::new();
        let mut call_arg_fact_ids = Vec::new();
        let is_extern_call =
            !original_name.is_empty() && self.known_extern_functions.contains(&original_name);
        if is_extern_call || original_name.contains("مقارن") {}
        for arg_expr in &call.arguments {
            let record_start = mir.move_records.len();
            let (mut arg_op, next_block) =
                self.lower_consuming_expression(arg_expr.as_ref(), mir, current_block, false);
            // For extern (FFI) functions, borrow all non-primitive arguments instead of moving them.
            // The C runtime reads but does not own the data.
            if is_extern_call {
                if let Operand::Move(_, place) = &arg_op {
                    let arg_type_id = self.infer_type_from_expression(arg_expr.as_ref(), mir);
                    let shahin_type = self.type_of(arg_type_id);
                    let needs_borrow = shahin_type.map(|t| !t.is_primitive()).unwrap_or(false);
                    if needs_borrow {
                        // Undo the Move -> use Copy instead so the NLL checker doesn't flag reuse
                        self.moved_locals.remove(&place.local());
                        self.definitely_moved_locals.remove(&place.local());
                        let copy_ty = if place.local() < mir.locals.len() {
                            mir.locals[place.local()].ty
                        } else {
                            self.semantic.number_type()
                        };
                        arg_op = Operand::Copy(copy_ty, place.clone());
                    }
                }
            }
            if let Some(fact) = Self::call_argument_move_fact_since(mir, record_start, &arg_op) {
                call_arg_fact_ids.push(fact);
            }
            args.push(arg_op);
            current_block = next_block;
        }
        if func_name == "shahin_array_push_move" && args.len() == 2 {
            args.push(Operand::Constant(
                self.semantic.number_type(),
                Constant::Int(8),
            ));
        }

        // Resolve generic free-form display only after lowering its argument.
        // The resulting MIR Operand carries the concrete TypeId even when the
        // legacy AST's variable lookup cannot recover it before lowering.
        if matches!(original_name.as_str(), "اطبع" | "اطبع_عدد" | "print_i64") && args.len() == 1
        {
            let is_shadowed_by_user_function = self
                .semantic
                .pool()
                .lookup(&original_name)
                .map_or(false, |sym| self.semantic.is_declared_function_symbol(sym));
            if !is_shadowed_by_user_function {
                let argument_type_id = match &args[0] {
                    Operand::Copy(type_id, place) | Operand::Move(type_id, place) => {
                        if place.is_simple() {
                            mir.locals
                                .get(place.local())
                                .map(|local| local.ty)
                                .or(Some(*type_id))
                        } else {
                            Some(*type_id)
                        }
                    }
                    Operand::Constant(type_id, _) => Some(*type_id),
                };
                if let Some(ShahinType::Struct(type_name, _)) =
                    argument_type_id.and_then(|type_id| self.type_of(type_id))
                {
                    let normalized_type_name =
                        crate::trait_checker::normalize_arabic_name(&type_name);
                    let impl_method = self
                        .semantic
                        .lookup_trait_impl_legacy("قابل_للطباعة", &normalized_type_name)
                        .and_then(|methods| methods.get("اطبع").cloned());
                    if let Some((params, ret)) = impl_method {
                        if params.len() == 1 {
                            let source_type_name = type_name.replace('\u{0647}', "\u{0629}");
                            let raw_name = format!("{}#اطبع", source_type_name);
                            func_name = NameSanitizer::sanitize(&raw_name);
                            func_op = Operand::Constant(
                                self.semantic.number_type(),
                                Constant::String(func_name.clone()),
                            );
                            return_type = ret;
                        }
                    }
                }
            }
        }

        if matches!(
            func_name.as_str(),
            "shahin_array_push"
                | "shahin_array_push_move"
                | "shahin_array_grow"
                | "shahin_array_free"
                | "shahin_array_insert_at"
                | "shahin_array_remove_at"
                // SH-ARRAY-ALGORITHM-LOWERING-IMPL-01: reverse/rotate/sort mutate
                // the array in place, so Legacy must publish the same Structural
                // fact Arena does (the audit requires both routes). `ابحث` is a
                // read and records nothing.
                | "shahin_array_reverse"
                | "shahin_array_rotate_left"
                | "shahin_array_sort"
        ) {
            if let Some(Operand::Copy(_, array_place) | Operand::Move(_, array_place)) =
                args.first()
            {
                mir.element_store_facts
                    .push(crate::mir::MirElementStoreFact {
                        array_place: Some(array_place.clone()),
                        mutation: crate::mir::MirElementMutation::Structural,
                        block: current_block,
                    });
            }
        }
        // B19 (#68/#21, D57/D58, PREREGISTRATION_B19): the EXPLICIT indexed
        // setter `مصفوفة_عين(م, i, v)` is a direct caller of the runtime
        // indexed write, but lowering recorded no `Set` fact for it — so the
        // gate had no candidate and the write was invisible (`مصفوفة_عين(م, 9,
        // 7)` on a length-2 array was accepted with "0 out-of-bounds"). Record
        // the candidate here, in the same generic builtin-call path that
        // records `push`/`free`. Canonical shape only (D57): three arguments,
        // first one a `Copy` of a whole local. A projected base (`م.حقل`) stays
        // outside this slice and records nothing (disclosed, pinned by b19_08).
        // The `م[i] = v`, array-literal and Arena direct-store arms build their
        // own call and their own fact, and never pass through here (D58).
        else if func_name == "shahin_array_set" && args.len() == 3 {
            if let Some(Operand::Copy(_, array_place)) = args.first() {
                if array_place.is_simple() {
                    mir.element_store_facts
                        .push(crate::mir::MirElementStoreFact {
                            array_place: Some(array_place.clone()),
                            mutation: crate::mir::MirElementMutation::Set(args[1].clone()),
                            block: current_block,
                        });
                }
            }
        }
        // B20 (#68/#21, D63): the TRUE 2D setter. Same generic path, same
        // canonical-shape rule: four arguments and a `Copy` of a whole local as
        // the handle. The fact carries both indices; the gate decides them
        // against the allocation site's declared shape (D62/D64), never against
        // a runtime dimension read.
        // B21 (#68, D72): the 2D reader. Same generic path, same canonical-shape
        // rule; a distinct fact, because a read is not a store.
        else if func_name == "shahin_array2d_get" && args.len() == 3 {
            if let Some(Operand::Copy(_, array_place)) = args.first() {
                if array_place.is_simple() {
                    mir.element2d_read_facts
                        .push(crate::mir::MirElement2dReadFact {
                            array_place: Some(array_place.clone()),
                            row: args[1].clone(),
                            col: args[2].clone(),
                            block: current_block,
                        });
                }
            }
        } else if func_name == "shahin_array2d_set" && args.len() == 4 {
            if let Some(Operand::Copy(_, array_place)) = args.first() {
                if array_place.is_simple() {
                    mir.element2d_store_facts
                        .push(crate::mir::MirElement2dStoreFact {
                            array_place: Some(array_place.clone()),
                            row: args[1].clone(),
                            col: args[2].clone(),
                            block: current_block,
                        });
                }
            }
        }

        self.mark_consumed_allocator_args(&func_name, &args);

        let is_void = return_type == ShahinType::Void;
        let var_type = self.intern_type(return_type);

        let map_block = mir.add_block();

        if is_void {
            let call_statement = mir
                .blocks
                .get(current_block)
                .map(|b| b.instructions.len())
                .unwrap_or(0);
            Self::reanchor_call_argument_moves(
                mir,
                current_block,
                &call_arg_fact_ids,
                call_statement,
            );
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: None,
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }
            (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                map_block,
            )
        } else {
            // D3-A: bind straight into the variable's slot when the caller offered it.
            let dest = match Self::take_call_dest(&mut dest_hint, mir, var_type) {
                Some(place) => place,
                None => {
                    let local_id = self.next_local_id;
                    self.next_local_id += 1;
                    mir.add_local(var_type, Mutability::Immutable, None);
                    Place::local_only(local_id)
                }
            };
            let dest_local = dest.local();

            // `lower_consuming_expression` anchors each move fact at the
            // current block tail. This branch appends `StorageLive` before the
            // Call terminator, so move records for its by-value arguments must
            // follow that terminator insertion to the new canonical site.
            let call_statement = mir
                .blocks
                .get(current_block)
                .map(|b| b.instructions.len() + 1)
                .unwrap_or(0);
            Self::reanchor_call_argument_moves(
                mir,
                current_block,
                &call_arg_fact_ids,
                call_statement,
            );

            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.push_instruction(Instruction::StorageLive(dest_local));
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: Some((dest.clone(), map_block)),
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }

            (Operand::Copy(var_type, dest), map_block)
        }
    }

    /// D3-A: use the binding's place as the call destination when it is a simple,
    /// type-compatible place. Consumes the hint so it is used at most once.
    fn take_call_dest(hint: &mut Option<Place>, mir: &MirFunction, ty: TypeId) -> Option<Place> {
        let place = hint.take()?;
        if !place.is_simple() {
            return None;
        }
        match mir.locals.get(place.local()) {
            Some(decl) if decl.ty == ty => Some(place),
            _ => None,
        }
    }

    /// Re-anchor argument MoveFacts at the final Call terminator. Argument
    /// lowering may split control flow, so its record can be in a predecessor
    /// block; the canonical FactId identifies the exact carrier record.
    fn reanchor_call_argument_moves(
        mir: &mut MirFunction,
        block: BlockId,
        fact_ids: &[crate::semantic_arena::FactId],
        terminator_statement: usize,
    ) {
        for record in &mut mir.move_records {
            if !record.terminal && record.fact.is_some_and(|fact| fact_ids.contains(&fact)) {
                record.location.block = block;
                record.location.statement = terminator_statement;
            }
        }
    }

    fn call_argument_move_fact_since(
        mir: &MirFunction,
        record_start: usize,
        operand: &Operand,
    ) -> Option<crate::semantic_arena::FactId> {
        let Operand::Move(_, place) = operand else {
            return None;
        };
        mir.move_records
            .get(record_start..)?
            .iter()
            .rev()
            .find(|record| record.place == *place)
            .and_then(|record| record.fact)
    }

    /// Lower a method call to MIR
    fn lower_method_call(
        &mut self,
        call: &MethodCall,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // SPECIAL CASE: Check if the object is an enum type name
        // This handles enum constructors like Result.success() or نتيجة.نجاح()
        let object_any = call.object.as_ref().as_any();
        if let Some(ident) = object_any.downcast_ref::<Identifier>() {
            let object_name = ident.value.clone();

            // Normalize the name to match what semantic analyzer uses (ه -> ة for consistency)
            let normalized_object_name = object_name.replace('\u{0647}', "\u{0629}");

            // Check if this name is an enum type in our type context
            // Try both original and normalized names
            let enum_info: Option<(String, Vec<EnumVariantInfo>, String)> = {
                // First try with normalized name
                if let Some(type_id) = self.lookup_by_name(&normalized_object_name) {
                    if let Some(ShahinType::Enum(enum_name, variants)) = self.type_of(type_id) {
                        let method_name = call.method.value.clone();
                        // Find the variant
                        if variants.iter().any(|v| v.name == method_name) {
                            Some((enum_name.clone(), variants.clone(), method_name))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else if let Some(type_id) = self.lookup_by_name(&object_name) {
                    // Try with original name
                    if let Some(ShahinType::Enum(enum_name, variants)) = self.type_of(type_id) {
                        let method_name = call.method.value.clone();
                        if variants.iter().any(|v| v.name == method_name) {
                            Some((enum_name.clone(), variants.clone(), method_name))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            // If we found it's an enum type, handle as enum constructor
            if let Some((enum_name, variants, method_name)) = enum_info {
                // Create a new local for the enum
                let local_id = self.next_local_id;
                self.next_local_id += 1;
                let enum_type_id =
                    self.intern_type(ShahinType::Enum(enum_name.clone(), variants.clone()));
                mir.add_local(enum_type_id, Mutability::Immutable, None);
                let place = Place::local_only(local_id);

                // Find variant discriminant
                let mut variant_discriminant = 0;
                for v in variants.iter() {
                    if v.name == method_name {
                        variant_discriminant = v.discriminant;
                        break;
                    }
                }

                // Lower arguments
                let mut current_block = block;
                let mut data_op = Operand::Constant(self.semantic.number_type(), Constant::Int(0));

                if !call.arguments.is_empty() {
                    // For enum constructors, the first argument is the data
                    let (arg_op, next_block) =
                        self.lower_expression(call.arguments[0].as_ref(), mir, current_block);
                    data_op = arg_op;
                    current_block = next_block;
                }

                // Create the enum value using StructConstruct
                if let Some(b) = mir.blocks.get_mut(current_block) {
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::StructConstruct {
                            result_ty: enum_type_id,
                            struct_type: format!("enum_{}", enum_name),
                            fields: vec![
                                (
                                    "tag".to_string(),
                                    Operand::Constant(
                                        self.semantic.number_type(),
                                        Constant::Int(variant_discriminant),
                                    ),
                                ),
                                ("data".to_string(), data_op),
                            ],
                        },
                    ));
                }

                return (Operand::Copy(enum_type_id, place), current_block);
            }
        }

        // Regular method call: First, lower the object (receiver)
        let (mut receiver_op, mut current_block) =
            self.lower_expression(call.object.as_ref(), mir, block);

        // Un-move the struct receiver so it can be properly dropped at scope exit.
        // The receiver is borrowed by reference below; the original should survive.
        if let Operand::Move(_, p) = &receiver_op {
            let local_id = p.local();
            if local_id < mir.locals.len() && !self.needs_drop(local_id, mir) {
                // Primitive type, keep as move
            } else {
                self.moved_locals.remove(&local_id);
                self.definitely_moved_locals.remove(&local_id);
                receiver_op = Operand::Copy(mir.locals[local_id].ty, p.clone());
            }
        }

        // Ensure receiver is passed by reference (&ذات)
        // If it's a reference to a reference (&&T), dereference until we have &T
        while let Some(inner_ty) = self.get_reference_inner_type(&receiver_op, mir) {
            if let ShahinType::Ref(_, _) = inner_ty {
                let deref_local = self.next_local_id;
                self.next_local_id += 1;
                let type_id = self.intern_type(inner_ty.clone());
                mir.add_local(type_id, Mutability::Immutable, None);
                let deref_place = Place::local_only(deref_local);

                if let Operand::Copy(_, p) | Operand::Move(_, p) = &receiver_op {
                    if let Some(b) = mir.blocks.get_mut(current_block) {
                        b.push_instruction(Instruction::Assign(
                            deref_place.clone(),
                            Rvalue::Dereference(type_id, p.clone()),
                        ));
                    }
                    // Fresh auto-deref temp (Ref-copy value): read-only reuse,
                    // never a canonical transfer. Copy, not Move.
                    receiver_op = Operand::Copy(type_id, deref_place);
                } else {
                    break;
                }
            } else {
                // Already a single reference (&T)
                break;
            }
        }

        // Determine the receiver kind for this method before any borrow creation
        let method_name = &call.method.value;
        let struct_name = self
            .get_struct_name(call.object.as_ref(), mir)
            .or_else(|| self.struct_name_from_operand(&receiver_op, mir))
            .unwrap_or_else(|| "Unknown".to_string());
        let normalized_struct_for_lookup = struct_name.replace('\u{0647}', "\u{0629}");
        let base_name_for_lookup = normalized_struct_for_lookup
            .split('<')
            .next()
            .unwrap_or(&normalized_struct_for_lookup)
            .to_string();
        let lookup_key = format!("{}#{}", base_name_for_lookup, method_name);
        let receiver_is_mut = self
            .method_receiver_kinds
            .get(&lookup_key)
            .is_some_and(|r| matches!(r, Some(crate::ast::Receiver::SelfMutRef)));
        let receiver_is_static = self
            .method_receiver_kinds
            .get(&lookup_key)
            .is_some_and(|r| r.is_none());
        let receiver_is_value = self
            .method_receiver_kinds
            .get(&lookup_key)
            .is_some_and(|r| matches!(r, Some(crate::ast::Receiver::SelfValue)));

        // If it's still not a reference, borrow it (T -> &T)
        if receiver_is_static {
            // Associated functions have no receiver operand and must not
            // synthesize a borrow of the type-name expression.
        } else if receiver_is_value {
            // By-value self: pass the value directly, no borrow needed
        } else if self.get_reference_inner_type(&receiver_op, mir).is_none() {
            let borrow_kind = if receiver_is_mut {
                BorrowKind::Mutable
            } else {
                BorrowKind::Shared
            };
            let mutable = matches!(borrow_kind, BorrowKind::Mutable);

            let borrow_local = self.next_local_id;
            self.next_local_id += 1;

            let receiver_type_id = self.infer_type_from_expression(call.object.as_ref(), mir);
            let receiver_shahin_ty = self
                .type_of(receiver_type_id)
                .unwrap_or(ShahinType::Unknown);
            let ref_ty = self.intern_type(ShahinType::Ref(Box::new(receiver_shahin_ty), mutable));

            mir.add_local(ref_ty, crate::mir::Mutability::Immutable, None);
            let borrow_place = Place::local_only(borrow_local);

            if let Operand::Copy(_, p) | Operand::Move(_, p) = &receiver_op {
                if let Some(b) = mir.blocks.get_mut(current_block) {
                    let stmt_idx = b.instructions.len();
                    b.push_instruction(Instruction::Assign(
                        borrow_place.clone(),
                        Rvalue::Borrow(ref_ty, borrow_kind, p.clone()),
                    ));
                    self.register_implicit_borrow(
                        mir,
                        borrow_kind,
                        p.clone(),
                        current_block,
                        stmt_idx,
                    );
                }
                // Fresh borrow temp holding a `&T` value (Copy-class): read-only
                // reuse, never a canonical transfer. Copy, not Move.
                receiver_op = Operand::Copy(ref_ty, borrow_place);
            } else if let Operand::Constant(_, _) = &receiver_op {
                // Move constant to local then borrow
                let temp_local = self.next_local_id;
                self.next_local_id += 1;
                let type_id = self.infer_type_from_expression(call.object.as_ref(), mir);
                mir.add_local(type_id, crate::mir::Mutability::Immutable, None);
                let temp_place = Place::local_only(temp_local);

                if let Some(b) = mir.blocks.get_mut(current_block) {
                    b.push_instruction(Instruction::Assign(
                        temp_place.clone(),
                        Rvalue::Use(type_id, receiver_op.clone()),
                    ));
                    let stmt_idx = b.instructions.len();
                    b.push_instruction(Instruction::Assign(
                        borrow_place.clone(),
                        Rvalue::Borrow(ref_ty, borrow_kind, temp_place.clone()),
                    ));
                    self.register_implicit_borrow(
                        mir,
                        borrow_kind,
                        temp_place,
                        current_block,
                        stmt_idx,
                    );
                }
                // Fresh borrow temp holding a `&T` value (Copy-class): read-only
                // reuse, never a canonical transfer. Copy, not Move.
                receiver_op = Operand::Copy(ref_ty, borrow_place);
            }
        }

        let normalized_struct = struct_name.replace('\u{0647}', "\u{0629}");

        // Extract type arguments from receiver if it's a generic struct
        let receiver_type_id = self.infer_type_from_expression(call.object.as_ref(), mir);
        let receiver_shahin_ty = self
            .type_of(receiver_type_id)
            .unwrap_or(ShahinType::Unknown);

        // Handle the receiver type - could be a Ref to a Generic
        let mut type_args: Vec<ShahinType> = Vec::new();
        let mut base_struct_name = normalized_struct.clone();

        // Dereference if needed to get to the actual type
        let inner_ty = match &receiver_shahin_ty {
            ShahinType::Ref(inner, _) => inner.as_ref(),
            _ => &receiver_shahin_ty,
        };

        // Extract type arguments from Generic type
        if let ShahinType::Generic(name, params) = inner_ty {
            base_struct_name = name.replace('\u{0647}', "\u{0629}");
            type_args = params.clone();
        } else if normalized_struct.contains('<') {
            // Struct name already contains type params in string form - this is handled below
        }

        // Build the function name: StructName#methodName with type arguments
        // Format: baseStruct#methodName__type1__type2 (matching lower_specialized_method)
        // Handle the case where base_struct_name already contains type params like "حاوية<عدد>"
        let (base_name, extracted_type_args) = if base_struct_name.contains('<') {
            // Extract type params from the name itself
            if let Some(start) = base_struct_name.find('<') {
                if let Some(end) = base_struct_name.rfind('>') {
                    let name_part = base_struct_name[..start].to_string();
                    let params_str = &base_struct_name[start + 1..end];
                    let mut args = Vec::new();
                    for p in params_str.split(',') {
                        let trimmed = p.trim();
                        args.push(
                            self.lookup_by_name(trimmed)
                                .map(|tid| self.type_of(tid).unwrap_or(ShahinType::Number))
                                .unwrap_or(ShahinType::Number),
                        );
                    }
                    (name_part, args)
                } else {
                    (base_struct_name.clone(), Vec::new())
                }
            } else {
                (base_struct_name.clone(), Vec::new())
            }
        } else {
            (base_struct_name.clone(), type_args)
        };

        // Use # separator to match how lower_specialized_method mangles names
        // This ensures the function name lookup matches
        let (raw_func_name, func_name) =
            Self::method_function_name(&base_name, method_name, &extracted_type_args);

        // Create a constant for the function name
        let func_op = Operand::Constant(
            self.semantic.number_type(),
            Constant::String(func_name.clone()),
        );

        // Convert receiver to pointer if needed
        // The method expects a pointer (&T) but we might be passing the value directly
        let receiver_arg = if receiver_is_static {
            receiver_op.clone()
        } else if receiver_is_value {
            // By-value self: the callee's first parameter IS the struct value.
            // Taking its address here would send a pointer the declared ABI
            // never mentions.
            receiver_op.clone()
        } else if matches!(receiver_op, Operand::Move(_, _) | Operand::Copy(_, _)) {
            // Same authority as the borrow step above: a `&T` and a `*T` local
            // are both already references and travel as-is.
            if self.get_reference_inner_type(&receiver_op, mir).is_some() {
                // Receiver is a reference - just pass it directly as pointer
                // The method expects &T and we're passing &T - this should work
                receiver_op
            } else {
                // Not a reference - take address to pass as pointer. The pointee
                // is the receiver's own canonical type; a name-only struct with an
                // empty layout would type this argument differently from the
                // callee's `self` slot.
                let pointee = match &receiver_op {
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => self
                        .type_of(*ty)
                        .unwrap_or(ShahinType::Struct(struct_name.clone(), Vec::new())),
                    _ => ShahinType::Struct(struct_name.clone(), Vec::new()),
                };
                let addr_local = self.next_local_id;
                self.next_local_id += 1;
                let addr_type_id =
                    self.intern_type(ShahinType::Ref(Box::new(pointee), receiver_is_mut));
                mir.add_local(addr_type_id, Mutability::Immutable, None);
                let addr_place = Place::local_only(addr_local);

                if let Operand::Move(_, p) | Operand::Copy(_, p) = &receiver_op {
                    let bk = if receiver_is_mut {
                        BorrowKind::Mutable
                    } else {
                        BorrowKind::Shared
                    };
                    let borrow_rvalue = Rvalue::Borrow(addr_type_id, bk, p.clone());
                    if let Some(b) = mir.blocks.get_mut(current_block) {
                        let stmt_idx = b.instructions.len();
                        b.push_instruction(Instruction::Assign(addr_place.clone(), borrow_rvalue));
                        self.register_implicit_borrow(mir, bk, p.clone(), current_block, stmt_idx);
                    }
                }

                // Fresh address temp holding a pointer value (Copy-class):
                // read-only reuse, never a canonical transfer. Copy, not Move.
                Operand::Copy(addr_type_id, addr_place)
            }
        } else {
            receiver_op
        };

        // Lower the arguments (including receiver as first arg)
        let mut args = if receiver_is_static {
            Vec::new()
        } else {
            vec![receiver_arg]
        };
        let mut call_arg_fact_ids = Vec::new();
        for arg_expr in &call.arguments {
            let record_start = mir.move_records.len();
            let (arg_op, next_block) =
                self.lower_consuming_expression(arg_expr.as_ref(), mir, current_block, false);
            if let Some(fact) = Self::call_argument_move_fact_since(mir, record_start, &arg_op) {
                call_arg_fact_ids.push(fact);
            }
            args.push(arg_op);
            current_block = next_block;
        }

        // The method definition may be lowered after this call site, so the
        // canonical signature tables are the authority, never a guess. If none
        // of them knows the callee, the call has no resolvable target: report
        // it instead of silently typing the result as a number. `Number` below
        // is only the `--force` continuation value, never an accepted fact.
        let resolved_return =
            self.lookup_method_return_type(&base_name, method_name, &extracted_type_args);
        let ret_shahin_ty = match &resolved_return {
            Some(rt) => self.specialize_type(rt.clone(), &std::collections::HashMap::new()),
            None => {
                self.emit_unresolved_method_return(format!(
                    "تعذّر تحديد نوع إرجاع الاستدعاء '{}' للطريقة '{}': لا توقيع مسجّل في سلطة التحليل الدلالي (الاسم المحسوب '{}')",
                    base_name, method_name, raw_func_name
                ));
                ShahinType::Number
            }
        };

        let var_type = self.intern_type(ret_shahin_ty.clone());

        let map_block = mir.add_block();

        let call_statement = mir
            .blocks
            .get(current_block)
            .map(|b| b.instructions.len() + 1)
            .unwrap_or(0);
        Self::reanchor_call_argument_moves(mir, current_block, &call_arg_fact_ids, call_statement);

        // A void method has no value slot: allocating one would emit
        // `alloca void`, which LLVM rejects. The inert operand is never read
        // because a void call can only appear as a statement.
        if ret_shahin_ty == ShahinType::Void {
            if let Some(b) = mir.blocks.get_mut(current_block) {
                b.terminator = Terminator::Call {
                    func: func_op,
                    args,
                    destination: None,
                    target: map_block,
                    unwind: map_block,
                    return_type: Some(var_type),
                };
            }
            return (
                Operand::Constant(self.semantic.number_type(), Constant::Int(0)),
                map_block,
            );
        }

        let local_id = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(var_type, Mutability::Immutable, None);
        let dest = Place::local_only(local_id);

        if let Some(b) = mir.blocks.get_mut(current_block) {
            b.push_instruction(Instruction::StorageLive(local_id));
            b.terminator = Terminator::Call {
                func: func_op,
                args,
                destination: Some((dest.clone(), map_block)),
                target: map_block,
                unwind: map_block,
                return_type: Some(var_type),
            };
        }

        (Operand::Copy(var_type, dest), map_block)
    }

    /// Get the struct name of an expression (if it is a struct or reference to one)
    fn get_struct_name(&self, expr: &dyn Expression, mir: &MirFunction) -> Option<String> {
        let any = expr.as_any();

        // Explicit dereference `*ptr`: the pointed-to type determines the struct
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.get_struct_name(prefix.right.as_ref(), mir);
            }
        }

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            if let Some(local_id) = self.lookup_var(&ident.value) {
                if local_id < mir.locals.len() {
                    let local = &mir.locals[local_id];
                    if let Some(mut ty) = self.type_of(local.ty) {
                        // Auto-dereference for struct name lookup
                        loop {
                            match ty {
                                ShahinType::Ref(inner, _) => ty = *inner,
                                ShahinType::Pointer(inner) => ty = *inner,
                                _ => break,
                            }
                        }

                        // Handle both Struct and Generic types
                        if let ShahinType::Struct(name, _) = &ty {
                            return Some(name.clone());
                        }
                        if let ShahinType::Generic(name, _) = &ty {
                            return Some(name.clone());
                        }
                    }
                }
            } else if ident.value == "ذات" || ident.value == "هذا" {
                // Special handling for 'self'/'this' - both Arabic forms
                if let Some(local_id) = self.lookup_var("ذات") {
                    if local_id < mir.locals.len() {
                        let local = &mir.locals[local_id];
                        if let Some(mut ty) = self.type_of(local.ty) {
                            // Auto-dereference for 'self'
                            loop {
                                match ty {
                                    ShahinType::Ref(inner, _) => ty = *inner,
                                    ShahinType::Pointer(inner) => ty = *inner,
                                    _ => break,
                                }
                            }

                            // Handle both Struct and Generic types
                            if let ShahinType::Struct(name, _) = &ty {
                                return Some(name.clone());
                            }
                            if let ShahinType::Generic(name, _) = &ty {
                                return Some(name.clone());
                            }
                        }
                    }
                }
            } else if let Some(type_id) = self.lookup_by_name(&ident.value) {
                // Associated calls use the type name as their syntactic
                // receiver. Resolve it directly so receiver metadata can
                // distinguish them from instance calls.
                if let Some(ShahinType::Struct(name, _) | ShahinType::Generic(name, _)) =
                    self.type_of(type_id)
                {
                    return Some(name.clone());
                }
            }
        }

        // Handle field access (e.g., a.b.method())
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            // Get the name of the struct that has this field
            if let Some(parent_struct) = self.get_struct_name(field.object.as_ref(), mir) {
                // Look up the field type in the parent struct
                if let Some(type_id) = self.lookup_by_name(&parent_struct) {
                    if let Some(ShahinType::Struct(_, fields)) = self.type_of(type_id) {
                        for (name, ty) in fields {
                            if name == field.field.value {
                                let mut current_ty = ty;

                                // Auto-dereference for nested struct lookup
                                loop {
                                    match current_ty {
                                        ShahinType::Ref(inner, _) => current_ty = *inner,
                                        ShahinType::Pointer(inner) => current_ty = *inner,
                                        _ => break,
                                    }
                                }

                                if let ShahinType::Struct(inner_name, _) = current_ty {
                                    return Some(inner_name.clone());
                                }
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Helper to get inner type if the operand is a reference
    fn get_reference_inner_type(&self, op: &Operand, mir: &MirFunction) -> Option<ShahinType> {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
            let local_id = place.local();
            if local_id < mir.locals.len() {
                let local = &mir.locals[local_id];
                if let Some(ty) = self.type_of(local.ty) {
                    if let ShahinType::Ref(inner, _) = ty {
                        return Some(*inner.clone());
                    }
                    // `&T` parameters are lowered to `ShahinType::Pointer(T)`
                    // in MIR (see resolve_type_identifier), so auto-deref must
                    // unwrap Pointer as well.
                    if let ShahinType::Pointer(inner) = ty {
                        return Some(*inner.clone());
                    }
                }
            }
        }
        None
    }

    /// Whether a pointee type can be deep-copied into an independent owner
    /// (Str via strdup, struct field-by-field, array element-by-element,
    /// or a primitive that needs no drop). Mirrors `type_deep_cloneable` in
    /// `mir_to_ir`.
    fn pointee_cloneable(&self, ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str => true,
            ShahinType::Struct(_, fields) => {
                fields.iter().all(|(_, f_ty)| self.pointee_cloneable(f_ty))
            }
            _ => !self.type_needs_drop(ty),
        }
    }

    /// Check if a local variable needs to be dropped
    fn needs_drop(&self, local_id: LocalId, mir: &MirFunction) -> bool {
        if local_id >= mir.locals.len() {
            return false;
        }
        // A runtime element handle is a borrowed view into memory the container
        // owns; dropping it would free a slot the array still references.
        if Self::local_is_borrowed_element_handle(mir, local_id) {
            return false;
        }
        let decl = &mir.locals[local_id];
        if let Some(ty) = self.type_of(decl.ty) {
            self.type_needs_drop(&ty)
        } else {
            false
        }
    }

    /// True when `local_id` is the destination of a runtime element-lvalue
    /// call (`shahin_array_element_handle` / `..._box`): the value is a view
    /// owned by the container, never by the temporary.
    pub(crate) fn local_is_borrowed_element_handle(mir: &MirFunction, local_id: LocalId) -> bool {
        mir.blocks.iter().any(|block| {
            let Terminator::Call {
                func: Operand::Constant(_, Constant::String(symbol)),
                destination: Some((place, _)),
                ..
            } = &block.terminator
            else {
                return false;
            };
            matches!(
                symbol.as_str(),
                "shahin_array_element_handle" | "shahin_array_element_box"
            ) && place.is_simple()
                && place.local() == local_id
        })
    }

    /// Recursively check if a type needs to be dropped
    fn type_needs_drop(&self, ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str | ShahinType::Array(..) => true,
            // Spec 04_ownership.md §3.6: `مؤشر` is a raw address value — Copy,
            // never destroyed by the scope sweep. Release is explicit (allocator
            // API / `تحرير`), and an automatic `@shahin_free` would double-free
            // any handle whose allocator is C (SAFE_FFI_CONTRACT INV-FFI-12).
            ShahinType::Pointer(_) => false,
            ShahinType::Struct(_, fields) => {
                fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))
            }
            ShahinType::Enum(_, variants) => variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))),
            ShahinType::Optional(inner) => self.type_needs_drop(inner),
            ShahinType::Generic(name, params) => {
                ShahinType::is_builtin_collection_type(name, params.len())
                    || params.iter().any(|p| self.type_needs_drop(p))
            }
            _ => false,
        }
    }

    /// Sibling owners a projected escape leaves behind (AO-LEGACY-PROJ-SIBLING-LEAK-01).
    ///
    /// The scope/return sweep used to exclude the *whole* root local whenever the
    /// escaping operand was a projected place (`ارجع ه.س`), so every other owned
    /// field of that aggregate left the frame without being destroyed — a silent
    /// destruction loss. Measured on the same source: the arena path emitted 3–5
    /// `shahin_free` sites (sibling destroyed) while this path emitted 1 (the
    /// caller's release of the returned field only), and the sibling leaked on
    /// every call.
    ///
    /// The escape transfers exactly the field on the path. The off-path owners
    /// still belong to this frame and must be destroyed. Walking the path also
    /// covers nested fields: at each level, the off-path owned fields are
    /// collected. A field that was already moved out is null at that field after
    /// the move, and field drops are null-guarded, so destroying it again is a
    /// no-op rather than a double free.
    ///
    /// Returns `None` (the caller then keeps today's whole-root exclusion) when a
    /// step is not a field projection or a layout is not registered, so an
    /// unanalysable shape is never mis-destroyed.
    fn projected_escape_siblings(
        &self,
        root: &ShahinType,
        local_id: LocalId,
        projection: &[Projection],
    ) -> Option<Vec<Place>> {
        let mut out: Vec<Place> = Vec::new();
        let mut prefix: Vec<Projection> = Vec::new();
        let mut ty = root.clone();
        for step in projection {
            let Projection::Field(index) = step else {
                return None;
            };
            let ShahinType::Struct(_, fields) = &ty else {
                return None;
            };
            let escaped = *index as usize;
            let (_, escaped_ty) = fields.get(escaped)?;
            for (ordinal, (_, field_ty)) in fields.iter().enumerate() {
                if ordinal == escaped || !self.type_needs_drop(field_ty) {
                    continue;
                }
                let mut path = prefix.clone();
                path.push(Projection::Field(ordinal as FieldId));
                out.push(Place::Local {
                    local: local_id,
                    projection: path,
                });
            }
            prefix.push(Projection::Field(escaped as FieldId));
            ty = escaped_ty.clone();
        }
        Some(out)
    }

    /// Helper to drop all active locals in a function, usually called before Return.
    fn drop_all_active_locals(
        &self,
        mir: &mut MirFunction,
        block: BlockId,
        exclude: Option<&Operand>,
    ) {
        // The local id range is function-wide, but a return block can be reached
        // from only one branch. Drop only values definitely initialized on every
        // path to this exact exit; sibling-branch temporaries must not be destroyed
        // here. Maybe-initialized cases remain visible to drop elaboration rather
        // than being guessed initialized.
        let initialized = definitely_initialized_locals_at_block_end(mir, block);

        // A projected escape (`ارجع ه.س`) excludes its root from the whole-local
        // sweep below — the escaped field is the caller's now — but the root's
        // other owned fields still die in this frame. Plan those destructions
        // before `mir.blocks` is borrowed mutably.
        let escape_siblings: Option<Vec<Place>> = match exclude {
            Some(Operand::Copy(_, place) | Operand::Move(_, place))
                if !place.projection().is_empty() =>
            {
                let local = place.local();
                // Parameters are caller memory: this frame owns none of their
                // fields, exactly like the `local_id >= mir.param_count` rule for
                // whole locals below.
                if local >= mir.param_count && initialized.contains(&local) {
                    mir.locals
                        .get(local)
                        .and_then(|decl| self.type_of(decl.ty))
                        .and_then(|ty| {
                            self.projected_escape_siblings(&ty, local, place.projection())
                        })
                } else {
                    None
                }
            }
            _ => None,
        };
        let locals_to_drop: HashSet<usize> = (0..self.next_local_id)
            .rev()
            .filter(|&local_id| {
                // Check if this local is excluded (e.g., it is the return value)
                let mut is_excluded = false;
                if let Some(Operand::Copy(_, p) | Operand::Move(_, p)) = exclude {
                    if p.local() == local_id {
                        is_excluded = true;
                    }
                }

                !is_excluded
                    && initialized.contains(&local_id)
                    // A by-value parameter is CALLER memory (continuations
                    // 22–23): this frame owns none of it and the backend never
                    // frees it (`is_param` in `Instruction::Drop`). Scheduling
                    // a drop here is a no-op in IR but tells the release axis
                    // this frame released the caller's allocation, which
                    // rejects a legal program with DBLFREE-RELEASE-R1
                    // (measured on `أرجع ن.الحالة` from a struct parameter).
                    && local_id >= mir.param_count
                    && !self.moved_locals.contains(&local_id)
                    // D2-C3: its scope-exit sweep already destroyed it.
                    && !self.scope_dropped.contains(&local_id)
                    && self.needs_drop(local_id, mir)
            })
            .collect();

        // Emit the drop instructions (the LIFO sweep). AO-OWNERSHIP-SECURITY
        // (Path B): the drop *records* are NOT captured here — the MIR drop
        // schedule is subsequently rewritten by `nll::insert_automatic_drops`
        // and `drop_elaboration::elaborate_drops`, so a record captured at this
        // point would desync from the shipping emission. The post-elaboration
        // snapshot in `generate_mir` is the authoritative source instead.
        if let Some(b) = mir.blocks.get_mut(block) {
            for local_id in (mir.param_count..self.next_local_id).rev() {
                if locals_to_drop.contains(&local_id) {
                    b.push_instruction(Instruction::Drop(
                        Place::local_only(local_id),
                        crate::mir::DROP_ID_UNASSIGNED,
                    ));
                }
                // AO-LEGACY-PROJ-SIBLING-LEAK-01: the excluded root keeps its
                // non-escaping owned fields alive only until this exit, so
                // destroy them here — after the whole-local drops above and
                // before the root's storage dies, in reverse field order (LIFO,
                // the same rule the whole-local sweep follows).
                if let Some(places) = &escape_siblings {
                    if places
                        .first()
                        .map_or(false, |place| place.local() == local_id)
                    {
                        for place in places.iter().rev() {
                            b.push_instruction(Instruction::Drop(
                                place.clone(),
                                crate::mir::DROP_ID_UNASSIGNED,
                            ));
                        }
                    }
                }
                if !self.moved_locals.contains(&local_id) {
                    // A scope-exit sweep may already have ended this local's
                    // storage in the SAME block (the top-level body scope ends
                    // in this block). Emitting it twice pins a duplicated
                    // `StorageDead(2), StorageDead(2)` shape in the MIR
                    // goldens and the parity-v2 observation; storage ends
                    // once per block.
                    let already_dead_here = b.instructions.iter().any(|instruction| {
                        matches!(instruction, Instruction::StorageDead(dead) if *dead == local_id)
                    });
                    if !already_dead_here {
                        b.push_instruction(Instruction::StorageDead(local_id));
                    }
                }
            }
        }
    }
}

/// Operands an `Rvalue` reads. `Borrow` and `Dereference` name places rather
/// than values, so they contribute nothing to the read set.
fn rvalue_operand_reads(rvalue: &Rvalue) -> Vec<&Operand> {
    match rvalue {
        Rvalue::Use(_, op) => vec![op],
        Rvalue::Borrow(_, _, _) | Rvalue::Dereference(_, _) => Vec::new(),
        Rvalue::BinaryOp(_, _, left, right) => vec![left, right],
        Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => vec![op],
        Rvalue::FieldAccess { object, .. } => vec![object],
        Rvalue::StructConstruct { fields, .. } => fields.iter().map(|(_, op)| op).collect(),
        Rvalue::VirtualCall { args, .. } => args.iter().collect(),
    }
}

fn rvalue_place_reads(rvalue: &Rvalue) -> Vec<&Place> {
    match rvalue {
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => vec![place],
        Rvalue::VirtualCall {
            receiver, vtable, ..
        } => vec![receiver, vtable],
        _ => Vec::new(),
    }
}

fn place_read_locals(place: &Place) -> Vec<LocalId> {
    let mut locals = vec![place.local()];
    for projection in place.projection() {
        if let Projection::Index(index_local) = projection {
            locals.push(*index_local);
        }
    }
    locals
}

/// Operands a terminator reads.
fn terminator_operand_reads(terminator: &Terminator) -> Vec<&Operand> {
    match terminator {
        Terminator::SwitchInt { discr, .. } => vec![discr],
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
            let mut reads = Vec::with_capacity(args.len() + 1);
            reads.push(func);
            reads.extend(args.iter());
            reads
        }
        Terminator::Return { value: Some(value) } => vec![value],
        Terminator::Throw { value, .. } | Terminator::Yield { value, .. } => vec![value],
        Terminator::InlineAsm { operands, .. } => operands
            .iter()
            .filter_map(|operand| match operand {
                InlineAsmOperand::In { value, .. }
                | InlineAsmOperand::InOut {
                    in_value: value, ..
                } => Some(value),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn terminator_place_reads(terminator: &Terminator) -> Vec<&Place> {
    match terminator {
        Terminator::DropAndContinue(place, _) => vec![place],
        Terminator::InlineAsm { operands, .. } => operands
            .iter()
            .filter_map(|operand| match operand {
                InlineAsmOperand::Out { place, .. }
                | InlineAsmOperand::InOut {
                    out_place: place, ..
                } => place.as_ref(),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn array_push_alias_candidates(func: &MirFunction) -> HashSet<LocalId> {
    array_push_alias_candidates_impl(func, false)
}

fn array_push_alias_stable_candidates(func: &MirFunction) -> HashSet<LocalId> {
    array_push_alias_candidates_impl(func, true)
}

fn array_push_alias_candidates_impl(func: &MirFunction, preserve_types: bool) -> HashSet<LocalId> {
    let mut aliases = HashSet::new();
    for block in &func.blocks {
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            args,
            destination: Some((place, _)),
            return_type,
            ..
        } = &block.terminator
        else {
            continue;
        };
        if symbol != "shahin_array_push" || !place.is_simple() {
            continue;
        }
        let dest = place.local();
        if preserve_types && return_type != &Some(func.locals[dest].ty) {
            continue;
        }
        if matches!(
            args.first(),
            Some(Operand::Copy(_, source) | Operand::Move(_, source))
                if source.local() != dest
        ) {
            aliases.insert(dest);
        }
    }

    loop {
        let mut changed = false;
        for block in &func.blocks {
            for instruction in &block.instructions {
                if let Instruction::Assign(dest, Rvalue::Use(_, Operand::Copy(_, place))) =
                    instruction
                {
                    if place.is_simple()
                        && dest.is_simple()
                        && (!preserve_types
                            || func.locals[dest.local()].ty == func.locals[place.local()].ty)
                        && aliases.contains(&place.local())
                        && aliases.insert(dest.local())
                    {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            return aliases;
        }
    }
}

pub(crate) fn array_push_alias_locals(func: &MirFunction) -> HashSet<LocalId> {
    let mut aliases = array_push_alias_stable_candidates(func);
    let mut unstable = HashSet::new();
    for local in 0..func.param_count {
        if aliases.contains(&local) {
            unstable.insert(local);
        }
    }
    for block in &func.blocks {
        for instruction in &block.instructions {
            if let Instruction::Assign(dest, rvalue) = instruction {
                if !dest.is_simple() || !aliases.contains(&dest.local()) {
                    continue;
                }
                let alias_definition = matches!(
                    rvalue,
                    Rvalue::Use(_, Operand::Copy(_, source))
                        if source.is_simple()
                            && aliases.contains(&source.local())
                            && func.locals[dest.local()].ty == func.locals[source.local()].ty
                );
                if !alias_definition {
                    unstable.insert(dest.local());
                }
            }
        }
        match &block.terminator {
            Terminator::Call {
                func: callee,
                args,
                destination: Some((place, _)),
                return_type,
                ..
            } if place.is_simple() && aliases.contains(&place.local()) => {
                let alias_definition = return_type == &Some(func.locals[place.local()].ty)
                    && matches!(
                        callee,
                        Operand::Constant(_, Constant::String(symbol))
                            if symbol == "shahin_array_push"
                    )
                    && matches!(
                        args.first(),
                        Some(Operand::Copy(_, source) | Operand::Move(_, source))
                            if source.local() != place.local()
                    );
                if !alias_definition {
                    unstable.insert(place.local());
                }
            }
            Terminator::Throw { catch_local_id, .. } if aliases.contains(catch_local_id) => {
                unstable.insert(*catch_local_id);
            }
            Terminator::InlineAsm { operands, .. } => {
                for operand in operands {
                    let place = match operand {
                        InlineAsmOperand::Out { place, .. }
                        | InlineAsmOperand::InOut {
                            out_place: place, ..
                        } => place.as_ref(),
                        _ => None,
                    };
                    if let Some(place) = place {
                        if place.is_simple() && aliases.contains(&place.local()) {
                            unstable.insert(place.local());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    loop {
        let mut changed = false;
        for block in &func.blocks {
            for instruction in &block.instructions {
                if let Instruction::Assign(dest, Rvalue::Use(_, Operand::Copy(_, source))) =
                    instruction
                {
                    if dest.is_simple()
                        && source.is_simple()
                        && aliases.contains(&dest.local())
                        && func.locals[dest.local()].ty == func.locals[source.local()].ty
                        && unstable.contains(&source.local())
                        && unstable.insert(dest.local())
                    {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    aliases.retain(|local| !unstable.contains(local));
    aliases
}

/// Normalize the result of `شاهين_array_push`.
///
/// The runtime returns the SAME descriptor it appended to, so a call-result
/// temporary is a borrowed VIEW of the first argument's array: it owns no
/// allocation and no destructor may run for it (the argument's owner releases
/// the array). A value use of that alias — storing it into a binding, a field,
/// a call argument or a return — would create a second owner of one
/// allocation, so it is reported and the program is rejected fail-closed rather
/// than compiled into a double free. Returns the alias locals that are read; a
/// discarded alias (`مصفوفة_اضف(م, عنصر)` as a statement) has its scope-exit
/// `Drop` removed here.
pub(crate) fn normalize_array_push_aliases(func: &mut MirFunction) -> Vec<LocalId> {
    // The alias is observed unless every transfer of it is a compiler-generated
    // copy chain that dies unread. An `إذا`/`طالما` block yields its trailing
    // expression, so a discarded push inside a block is copied into an unnamed
    // block-result temporary; that copy is not a value use. A named binding, a
    // projected store, a call argument or a return is.
    let named: HashSet<LocalId> = func
        .locals
        .iter()
        .enumerate()
        .filter_map(|(id, decl)| decl.name.as_ref().map(|_| id as LocalId))
        .collect();
    let mut observed_direct: HashSet<LocalId> = HashSet::new();
    for block in &func.blocks {
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            destination: Some((place, _)),
            ..
        } = &block.terminator
        else {
            continue;
        };
        if symbol != "shahin_array_push" {
            continue;
        }
        if !place.is_simple() {
            observed_direct.insert(place.local());
        } else if named.contains(&place.local()) {
            observed_direct.insert(place.local());
        }
    }
    let carried = array_push_alias_candidates(func);
    if carried.is_empty() {
        return observed_direct.into_iter().collect();
    }

    let type_preserving = array_push_alias_stable_candidates(func);
    let stable = array_push_alias_locals(func);
    let mut read_aliases: HashSet<LocalId> = observed_direct;
    read_aliases.extend(type_preserving.difference(&stable).copied());
    for block in &func.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                if !place.is_simple() {
                    for local in place_read_locals(place) {
                        if carried.contains(&local) {
                            read_aliases.insert(local);
                        }
                    }
                }
            }
            if let Instruction::Assign(dest, rvalue) = instruction {
                if !dest.is_simple() {
                    for local in place_read_locals(dest) {
                        if carried.contains(&local) {
                            read_aliases.insert(local);
                        }
                    }
                }
                if let Rvalue::Use(_, Operand::Copy(_, place)) = rvalue {
                    if carried.contains(&place.local()) {
                        for local in place_read_locals(place) {
                            if !place.is_simple()
                                || !dest.is_simple()
                                || named.contains(&dest.local())
                            {
                                read_aliases.insert(local);
                            }
                        }
                        continue;
                    }
                }
                for place in rvalue_place_reads(rvalue) {
                    for local in place_read_locals(place) {
                        if carried.contains(&local) {
                            read_aliases.insert(local);
                        }
                    }
                }
                for op in rvalue_operand_reads(rvalue) {
                    if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
                        for local in place_read_locals(place) {
                            if carried.contains(&local) {
                                read_aliases.insert(local);
                            }
                        }
                    }
                }
            }
        }
        for op in terminator_operand_reads(&block.terminator) {
            if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
                for local in place_read_locals(place) {
                    if carried.contains(&local) {
                        read_aliases.insert(local);
                    }
                }
            }
        }
        for place in terminator_place_reads(&block.terminator) {
            for local in place_read_locals(place) {
                if carried.contains(&local) {
                    read_aliases.insert(local);
                }
            }
        }
        if let Terminator::Call {
            destination: Some((place, _)),
            ..
        } = &block.terminator
        {
            if !place.is_simple() {
                for local in place_read_locals(place) {
                    if carried.contains(&local) {
                        read_aliases.insert(local);
                    }
                }
            }
        }
    }

    // A discarded alias is not an owner: retire its scope-exit destruction (and
    // that of every unnamed temporary that merely carries it).
    for block in &mut func.blocks {
        block.instructions.retain(|instruction| {
            !matches!(
                instruction,
                Instruction::Drop(place, _)
                    if place.is_simple()
                        && stable.contains(&place.local())
                        && !read_aliases.contains(&place.local())
            )
        });
    }

    read_aliases.into_iter().collect()
}

pub(crate) fn array_push_alias_diagnostic(func: &MirFunction) -> String {
    format!(
        "نتيجة 'مصفوفة_اضف' هي المصفوفة نفسها (مرجع)، ولا يمكن استعمالها كقيمة مستقلة في الدالة '{}': استخدم العبارة وحدها، مثال: مصفوفة_اضف(م, عنصر)",
        func.name.as_deref().unwrap_or("<مجهولة>")
    )
}

/// Compute the locals definitely initialized at a block's instruction endpoint.
/// This is a must-analysis over the currently lowered MIR, used only to avoid
/// placing cleanup drops for values that exist exclusively on sibling paths.
pub(crate) fn definitely_initialized_locals_at_block_end(
    mir: &MirFunction,
    target: BlockId,
) -> HashSet<LocalId> {
    definitely_initialized_locals_before_statement(mir, target, usize::MAX)
}

pub(crate) fn definitely_initialized_locals_before_statement(
    mir: &MirFunction,
    target: BlockId,
    statement: usize,
) -> HashSet<LocalId> {
    use std::collections::VecDeque;

    if mir.blocks.is_empty() || target >= mir.blocks.len() {
        return HashSet::new();
    }
    let cfg = crate::mir_cfg::MirCfg::build(mir);
    let mut incoming: HashMap<BlockId, HashSet<LocalId>> = HashMap::new();
    let mut queue = VecDeque::new();
    incoming.insert(
        cfg.entry,
        (0..mir.param_count.min(mir.locals.len())).collect(),
    );
    queue.push_back(cfg.entry);

    while let Some(block_id) = queue.pop_front() {
        let Some(block) = mir.blocks.get(block_id) else {
            continue;
        };
        let Some(mut out) = incoming.get(&block_id).cloned() else {
            continue;
        };
        for instruction in &block.instructions {
            match instruction {
                Instruction::Assign(destination, value) => {
                    consume_mir_rvalue_moves(value, &mut out);
                    if destination.is_simple() {
                        out.insert(destination.local());
                    }
                }
                Instruction::Drop(place, _) => {
                    if place.is_simple() {
                        out.remove(&place.local());
                    }
                }
                Instruction::StorageDead(local) => {
                    out.remove(local);
                }
                Instruction::StorageLive(_) => {}
            }
        }
        consume_mir_terminator_moves(&block.terminator, &mut out);

        for &successor in cfg.succs.get(&block_id).into_iter().flatten() {
            if !cfg.reachable.contains(&successor) {
                continue;
            }
            let mut edge = out.clone();
            if let Terminator::Call {
                destination: Some((place, normal_target)),
                ..
            } = &block.terminator
            {
                if *normal_target == successor && place.is_simple() {
                    edge.insert(place.local());
                }
            }
            if let Terminator::Throw {
                catch_block,
                catch_local_id,
                ..
            } = &block.terminator
            {
                if *catch_block == successor {
                    edge.insert(*catch_local_id);
                }
            }
            let changed = match incoming.get_mut(&successor) {
                Some(existing) => {
                    let old_len = existing.len();
                    // Pure intersection: a local is definitely initialised at a
                    // merge only when every incoming edge initialises it (R3).
                    existing.retain(|local| edge.contains(local));
                    existing.len() != old_len
                }
                None => {
                    incoming.insert(successor, edge);
                    true
                }
            };
            if changed {
                queue.push_back(successor);
            }
        }
    }

    let mut initialized = incoming.remove(&target).unwrap_or_default();
    if let Some(block) = mir.blocks.get(target) {
        for (statement_index, instruction) in block.instructions.iter().enumerate() {
            if statement_index >= statement {
                break;
            }
            match instruction {
                Instruction::Assign(destination, value) => {
                    consume_mir_rvalue_moves(value, &mut initialized);
                    if destination.is_simple() {
                        initialized.insert(destination.local());
                    }
                }
                Instruction::Drop(place, _) if place.is_simple() => {
                    initialized.remove(&place.local());
                }
                Instruction::StorageDead(local) => {
                    initialized.remove(local);
                }
                Instruction::StorageLive(local) => {
                    initialized.insert(*local);
                }
                _ => {}
            }
        }
    }
    initialized
}

fn consume_mir_operand_move(operand: &Operand, initialized: &mut HashSet<LocalId>) {
    if let Operand::Move(_, place) = operand {
        if place.is_simple() {
            initialized.remove(&place.local());
        }
    }
}

fn consume_mir_rvalue_moves(value: &Rvalue, initialized: &mut HashSet<LocalId>) {
    match value {
        Rvalue::Use(_, operand) | Rvalue::UnaryOp(_, _, operand) | Rvalue::Cast(_, operand, _) => {
            consume_mir_operand_move(operand, initialized);
        }
        Rvalue::BinaryOp(_, _, left, right) => {
            consume_mir_operand_move(left, initialized);
            consume_mir_operand_move(right, initialized);
        }
        Rvalue::FieldAccess { object, .. } => consume_mir_operand_move(object, initialized),
        Rvalue::StructConstruct { fields, .. } => {
            for (_, operand) in fields {
                consume_mir_operand_move(operand, initialized);
            }
        }
        Rvalue::VirtualCall { args, .. } => {
            for operand in args {
                consume_mir_operand_move(operand, initialized);
            }
        }
        Rvalue::Borrow(..) | Rvalue::Dereference(..) => {}
    }
}

fn consume_mir_terminator_moves(terminator: &Terminator, initialized: &mut HashSet<LocalId>) {
    match terminator {
        Terminator::SwitchInt { discr, .. } => consume_mir_operand_move(discr, initialized),
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
            consume_mir_operand_move(func, initialized);
            for argument in args {
                consume_mir_operand_move(argument, initialized);
            }
        }
        Terminator::Return { value: Some(value) } | Terminator::Throw { value, .. } => {
            consume_mir_operand_move(value, initialized);
        }
        Terminator::DropAndContinue(place, _) if place.is_simple() => {
            initialized.remove(&place.local());
        }
        _ => {}
    }
}

/// Generate MIR from a program after semantic analysis
/// Takes the struct and enum definitions from the semantic analyzer
/// Also takes required_instantiations for generic function monomorphization
/// Also takes instantiated_struct_types for generic struct instantiation
/// Returns: (functions, errors)
pub fn get_c_runtime_name(name: &str) -> String {
    let sanitized = crate::name_sanitizer::NameSanitizer::sanitize(name);
    // Use a hashmap keyed by sanitized (hex-encoded) names to avoid encoding issues
    #[rustfmt::skip]
    let map: std::collections::HashMap<&str, &str> = {
        let mut m = std::collections::HashMap::new();
        // I/O functions
        // ????, ????_???, ?????_???
        m.insert("w_x627x637x628x639", "print_i64");
        m.insert("w_x627x637x628x639_x639x62fx64fx62f", "print_i64");
        m.insert("w_x637x628x627x639x647_x639x62fx64fx62f", "print_i64");
        m.insert("w_x627x637x628x639_x631x642x645", "print_i64");
        // ????_????, ?????_????
        m.insert("w_x627x637x628x639_x639x630x631x64a", "print_double");
        m.insert("w_x637x628x627x639x647_x639x630x631x64a", "print_double");
        // ?????, ?????, ????_??, ????_????, ????_???
        m.insert("w_x637x628x627x639x647", "print_str");
        m.insert("w_x637x628x627x639x647", "print_str");
        m.insert("w_x627x637x628x639_x646x635", "print_str");
        m.insert("w_x627x637x628x639_x646x635x648x635", "print_str");
        m.insert("w_x627x637x628x639_x646x635x647", "print_str");
        // Read functions
        m.insert("w_x642x631x623", "read_i64");
        m.insert("w_x627x642x631x623", "read_i64");
        // ?????_????
        m.insert("w_x642x627x626x645x647_x62cx62fx64ax62f", "shahin_dict_new");
        m.insert("w_x642x627x645x648x633_x62cx62fx64ax62f", "shahin_dict_new");
        // String functions
        m.insert("w_x62dx631x641_x641x64a_x645x648x636x639", "shahin_char_at");
        m.insert("w_x62dx631x641_x627x644x64a_x646x635", "shahin_char_to_string");
        m.insert("w_x637x648x644_x646x635", "shahin_strlen");
        m.insert("w_x631x628x637_x646x635x648x635", "shahin_string_concat");
        m.insert("w_x645x642x627x631x646x647_x646x635x648x635", "shahin_str_compare");
        m.insert("w_x646x635_x641x631x639x64a", "shahin_string_substring");
        // عدد_إلى_نص / عدد_الي_نص (normalized) -> shahin_number_to_string
        m.insert("w_x639x62fx62f_x627x644x64a_x646x635", "shahin_number_to_string");
        m.insert("w_x639x62fx62f_x625x644x649_x646x635", "shahin_number_to_string");
        // منطقي_إلى_نص / منطقي_الي_نص (normalized) -> shahin_bool_to_string
        m.insert("w_x645x646x637x642x64a_x627x644x64a_x646x635", "shahin_bool_to_string");
        m.insert("w_x645x646x637x642x64a_x625x644x649_x646x635", "shahin_bool_to_string");
        // نص_إلى_عدد / نص_الي_عدد (normalized) -> shahin_string_to_number
        m.insert("w_x646x635_x627x644x64a_x639x62fx62f", "shahin_string_to_number");
        m.insert("w_x646x635_x625x644x649_x639x62fx62f", "shahin_string_to_number");
        // Main function
        m.insert("w_x627x644x631x623x64ax633x64ax647", "shahin_main");
        m.insert("w_x627x644x631x623x64ax633x64ax647", "shahin_main");
        // Show error
        m.insert("w_x627x638x647x631_x62dx637x623", "shahin_show_error");
        m
    };
    if let Some(&c_name) = map.get(sanitized.as_str()) {
        c_name.to_string()
    } else if let Some(runtime) = builtin_runtime_name(name) {
        // A definition-name mapping this sanitized table never carried (F6-b).
        runtime.to_string()
    } else {
        sanitized
    }
}

#[deprecated(note = "legacy MIR route; use the arena route (arena_to_mir) as the authority")]
pub fn generate_mir_from_program(
    programs: &[&Program],
    struct_defs: &HashMap<String, Vec<(String, ShahinType)>>,
    enum_defs: &HashMap<String, Vec<EnumVariantInfo>>,
    required_instantiations: &HashMap<String, HashSet<Vec<ShahinType>>>,
    instantiated_struct_types: &HashMap<String, ShahinType>,
    semantic: &mut SemanticArena,
) -> (
    Vec<MirFunction>,
    crate::diagnostic_collector::DiagnosticCollector,
) {
    let mut converter = AstToMir::new(semantic);
    // Initialize type context with struct and enum definitions from semantic analysis
    converter.init_struct_types(struct_defs);
    converter.init_enum_types(enum_defs);
    // Set the required instantiations for monomorphization
    converter.required_instantiations = required_instantiations.clone();
    // Initialize instantiated generic struct types
    converter.init_instantiated_types(instantiated_struct_types);
    let mut functions = Vec::new();
    for program in programs {
        functions.extend(converter.generate_mir(program));
    }
    let diagnostics = converter.diagnostics;

    // ABI invariant (`AO-RUNTIME-SOUNDNESS-01` §10, S4): a MirFunction that reaches code
    // generation without a canonical return type makes `get_function_return_type` panic
    // ("Refusing to guess a return type"). The panic is correct but useless for diagnosis:
    // it fires in the consumer and says nothing about which lowering produced the function.
    //
    // This reports the invariant at the PRODUCER boundary, with the flags that identify the
    // lowering path, and only when explicitly asked for. It never changes what is compiled.
    if std::env::var("SHAHIN_DUMP_NONE_RETTYPE").is_ok() {
        let mut offenders = 0usize;
        for f in &functions {
            if f.return_type.is_none() {
                offenders += 1;
                eprintln!(
                    "[NONE-RETTYPE] fn={:?} entry={} priority={} returns_struct={} params={} locals={} blocks={}",
                    f.name,
                    f.is_entry,
                    f.entry_priority,
                    f.returns_struct,
                    f.param_count,
                    f.locals.len(),
                    f.blocks.len()
                );
            }
        }
        if offenders == 0 {
            eprintln!("[NONE-RETTYPE] none");
        } else {
            eprintln!("[NONE-RETTYPE] total={}", offenders);
        }
    }

    // `--dump-before <path>`: the shipping MIR exactly as LOWERED, i.e. before the
    // pass pipeline touches it. `main` hands the path over through this variable
    // (the alternative -- a new parameter on `generate_mir_from_program` -- would
    // break every one of its call sites, including the whole test suite).
    if let Ok(dump_path) = std::env::var("SHAHIN_DUMP_MIR_BEFORE") {
        let dump_path = dump_path.trim();
        if !dump_path.is_empty() {
            let mut out = String::from("; Shahin MIR dump -- as lowered, before optimize_mir [GATE-REC-SRC] phase=pre-optimize\n");
            out.push_str(&format!("; functions: {}\n\n", functions.len()));
            for f in &functions {
                out.push_str(&format!("{:#?}\n", f));
            }
            match std::fs::write(dump_path, out) {
                Ok(()) => eprintln!(
                    "[DUMP-BEFORE] wrote {} MIR function(s) to {}",
                    functions.len(),
                    dump_path
                ),
                Err(e) => eprintln!("[DUMP-BEFORE] could not write {}: {}", dump_path, e),
            }
        }
    }

    // Apply MIR optimizations to all functions
    for func in &mut functions {
        if std::env::var("SHAHIN_NO_MIR_OPT").is_ok() {
            continue;
        }
        let before = func.emitted_drop_ids();
        // WP-B1/B2/B3 (AO-MIR-RECORD-LOCATION-SYNC-1B): the lowering optimizer
        // runs the same pass pipeline, but every index-removing sub-pass reports
        // an explicit per-block shift map that is applied to the location-keyed
        // records. This keeps move/drop/borrow record coordinates in sync with
        // the final lowered MIR, so no committed carrier is left at a stale
        // statement index (the root cause of the lowering-path false Reject).
        let changes = mir_optimize::optimize_mir_maintaining_records(func);
        if changes > 0 {
            // Log optimization changes if needed
        }
        // (P2 / owner condition 3) `optimize_mir` is a block-removing transform
        // between `S*` and the PassManager (it calls `dead_code_elimination`).
        // Any `Drop` carried away with an unreachable block is retired
        // explicitly with reason `Unreachable` — never a silent loss. Identity
        // is the key, so a merge/renumber elsewhere cannot mask a real removal.
        let after = func.emitted_drop_ids();
        let removed: Vec<DropId> = before
            .into_iter()
            .filter(|id| !after.contains(id))
            .collect();
        if !removed.is_empty() {
            func.retire_drops(&removed, DropRetireReason::Unreachable);
        }
        // Stage 1B (Design C / C1-3): `optimize_mir` removes unreachable blocks
        // (and dead instructions) during lowering, before `canonicalize` runs.
        // Densify block ids and migrate every location-keyed record here so the
        // lowering output is self-consistent for any caller, independent of the
        // PassManager pipeline.
        crate::mir_canonicalize::renumber_blocks(func);
    }

    (functions, diagnostics)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ast_to_mir_creation() {
        let mut semantic = SemanticArena::new();
        let converter = AstToMir::new(&mut semantic);
        assert_eq!(converter.next_local_id, 0);
    }

    #[test]
    fn test_generate_mir_empty_program() {
        let mut semantic = SemanticArena::new();
        let mut converter = AstToMir::new(&mut semantic);
        let program = Program {
            span: SourceSpan::default(),
            statements: vec![],
        };
        let functions = converter.generate_mir(&program);
        assert!(functions.is_empty());
    }

    fn parse_program_for_test(source: &str) -> Program {
        let mut session = crate::compiler_session::CompilerSession::default();
        let lexer = crate::lexer::Lexer::new(source);
        let mut parser =
            crate::parser::Parser::new(lexer, &mut session, crate::source_manager::FileId::new());
        let program = parser.parse_program();
        assert!(
            parser.errors().is_empty(),
            "parse errors: {:?}",
            parser.errors()
        );
        program
    }

    /// `كرر N { ... }` is a parser-level `RepeatExpression`. Before this fix the
    /// lowering dispatcher had no arm for it and skipped the whole statement, so
    /// the body silently vanished from the MIR (a silent miscompile). The body
    /// must lower exactly once, behind a counter/condition scaffold.
    #[test]
    fn test_repeat_expression_body_is_lowered() {
        let program = parse_program_for_test("دالة الرئيسيه() { كرر 3 { اطبع(\"مرحبا\") } }");
        let mut semantic = SemanticArena::new();
        let mut converter = AstToMir::new(&mut semantic);
        let functions = converter.generate_mir(&program);
        assert!(
            converter.diagnostics.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            converter.diagnostics.diagnostics()
        );
        let func = functions.first().expect("one function");
        assert!(
            func.blocks.len() >= 5,
            "repeat loop needs entry/cond/body/inc/exit blocks, got {}",
            func.blocks.len()
        );
        let calls = func
            .blocks
            .iter()
            .filter(|b| matches!(b.terminator, Terminator::Call { .. }))
            .count();
        assert_eq!(calls, 1, "the repeat body's print call must be lowered");
        let string_constants = func
            .blocks
            .iter()
            .flat_map(|b| {
                let from_instructions = b.instructions.iter().filter_map(|i| match i {
                    Instruction::Assign(_, rvalue) => Some(rvalue),
                    _ => None,
                });
                from_instructions
            })
            .filter(|rvalue| {
                matches!(
                    rvalue,
                    Rvalue::Use(_, Operand::Constant(_, Constant::String(_)))
                )
            })
            .count()
            + func
                .blocks
                .iter()
                .filter(|b| {
                    matches!(
                        &b.terminator,
                        Terminator::Call { args, .. }
                            if args.iter().any(|a| matches!(
                                a,
                                Operand::Constant(_, Constant::String(_))
                            ))
                    )
                })
                .count();
        assert_eq!(
            string_constants, 1,
            "the body literal must survive lowering"
        );
        let branch = func
            .blocks
            .iter()
            .filter(|b| matches!(b.terminator, Terminator::SwitchInt { .. }))
            .count();
        assert_eq!(branch, 1, "the loop condition must branch to the body");
    }

    /// A NORMALIZED `LoopExpression` reaching the legacy lowering is now
    /// handled directly: the loop body survives lowering.
    #[test]
    fn test_normalized_loop_expression_is_lowered() {
        let program =
            parse_program_for_test("دالة الرئيسيه() { متغير س = 0 طالما س < 3 { س = س + 1 } }");
        let normalized = crate::normalizer::normalize_program(&program);
        let mut semantic = SemanticArena::new();
        let mut converter = AstToMir::new(&mut semantic);
        let mir = converter.generate_mir(&normalized);
        assert!(
            !mir.is_empty(),
            "a normalized loop must produce MIR, got none"
        );
        let func = &mir[0];
        let switch_count = func
            .blocks
            .iter()
            .filter(|b| matches!(b.terminator, Terminator::SwitchInt { .. }))
            .count();
        assert_eq!(switch_count, 1, "the loop condition must branch to the body");
    }

    /// The lexer folds identifiers (`أ|إ|آ→ا`, `ة→ه`, `ى→ي`), so a call site
    /// and the canonical table spelling differ. Both must resolve to the same
    /// runtime symbol; otherwise the memory API links as a mangled user symbol.
    #[test]
    fn test_memory_runtime_name_matches_lexer_normalisation() {
        assert_eq!(get_c_runtime_name("حجز"), "shahin_malloc");
        assert_eq!(
            get_c_runtime_name(
                "\u{0630}\u{0627}\u{0643}\u{0631}\u{0629}_\u{0627}\u{062d}\u{0635}\u{0644}"
            ),
            "shahin_malloc"
        );
        assert_eq!(
            get_c_runtime_name(
                "\u{0630}\u{0627}\u{0643}\u{0631}\u{0647}_\u{0627}\u{062d}\u{0635}\u{0644}"
            ),
            "shahin_malloc"
        );
        assert_eq!(
            get_c_runtime_name(
                "\u{0630}\u{0627}\u{0643}\u{0631}\u{0629}_\u{0623}\u{0631}\u{062c}\u{0639}"
            ),
            "shahin_free"
        );
        assert_eq!(
            get_c_runtime_name(
                "\u{0630}\u{0627}\u{0643}\u{0631}\u{0647}_\u{0627}\u{0631}\u{062c}\u{0639}"
            ),
            "shahin_free"
        );
        assert_eq!(
            get_c_runtime_name("\u{0646}\u{0633}\u{062e}_\u{0630}\u{0627}\u{0643}\u{0631}\u{0647}"),
            "shahin_copy_memory"
        );
    }

    fn push_call(destination: LocalId, source: LocalId, return_type: TypeId) -> Terminator {
        Terminator::Call {
            func: Operand::Constant(TypeId(0), Constant::String("shahin_array_push".to_string())),
            args: vec![
                Operand::Copy(return_type, Place::local_only(source)),
                Operand::Constant(TypeId(0), Constant::Int(30)),
            ],
            destination: Some((Place::local_only(destination), 1)),
            target: 1,
            unwind: 1,
            return_type: Some(return_type),
        }
    }

    fn drop_locals(func: &MirFunction) -> Vec<LocalId> {
        func.blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .filter_map(|instruction| match instruction {
                Instruction::Drop(place, _) if place.is_simple() => Some(place.local()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn discarded_push_copy_chain_retires_only_alias_drops() {
        let mut semantic = SemanticArena::new();
        let array = semantic.array_type(semantic.number_type());
        let mut func = MirFunction::new();
        func.name = Some("shahin_main".to_string());
        func.add_local(array, Mutability::Mutable, Some("م".to_string()));
        func.add_local(array, Mutability::Immutable, None);
        func.add_local(array, Mutability::Immutable, None);
        let call = func.add_block();
        func.block_mut(call).terminator = push_call(1, 0, array);
        let exit = func.add_block();
        func.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(1), Operand::Copy(TypeId(1), Place::local_only(1))),
            ),
            Instruction::Drop(Place::local_only(2), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        func.block_mut(exit).terminator = Terminator::Return { value: None };

        assert!(normalize_array_push_aliases(&mut func).is_empty());
        assert_eq!(drop_locals(&func), vec![0]);
        crate::nll::insert_automatic_drops(&mut func, &semantic);
        crate::nll::insert_escape_drops(&mut func, &semantic);
        let drops = drop_locals(&func);
        assert!(!drops.contains(&1));
        assert!(!drops.contains(&2));
        assert!(drops.contains(&0));

        let mut redefined = MirFunction::new();
        redefined.add_local(array, Mutability::Mutable, Some("م".to_string()));
        redefined.add_local(array, Mutability::Immutable, None);
        redefined.add_local(array, Mutability::Immutable, None);
        redefined.add_local(array, Mutability::Immutable, None);
        let call = redefined.add_block();
        redefined.block_mut(call).terminator = push_call(1, 0, array);
        let exit = redefined.add_block();
        redefined.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(1), Operand::Copy(TypeId(1), Place::local_only(1))),
            ),
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(1), Operand::Constant(TypeId(0), Constant::Int(7))),
            ),
            Instruction::Assign(
                Place::local_only(3),
                Rvalue::Use(TypeId(1), Operand::Copy(TypeId(1), Place::local_only(2))),
            ),
            Instruction::Drop(Place::local_only(3), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(2), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        redefined.block_mut(exit).terminator = Terminator::Return { value: None };
        let mut observed = normalize_array_push_aliases(&mut redefined);
        observed.sort_unstable();
        assert_eq!(observed, vec![2, 3]);
        assert_eq!(drop_locals(&redefined), vec![3, 2, 0]);

        let mut caught = MirFunction::new();
        caught.add_local(array, Mutability::Mutable, Some("م".to_string()));
        caught.add_local(array, Mutability::Immutable, None);
        caught.add_local(array, Mutability::Immutable, None);
        let call = caught.add_block();
        caught.block_mut(call).terminator = push_call(1, 0, array);
        let exit = caught.add_block();
        caught.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(1), Operand::Copy(TypeId(1), Place::local_only(1))),
            ),
            Instruction::Drop(Place::local_only(2), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        caught.block_mut(exit).terminator = Terminator::Throw {
            value: Operand::Constant(TypeId(0), Constant::Int(7)),
            catch_block: 1,
            cleanup_block: 1,
            catch_local_id: 2,
        };
        assert_eq!(normalize_array_push_aliases(&mut caught), vec![2]);
        assert_eq!(drop_locals(&caught), vec![2, 0]);

        let mut indirect = MirFunction::new();
        indirect.add_local(array, Mutability::Mutable, Some("م".to_string()));
        indirect.add_local(array, Mutability::Immutable, None);
        indirect.add_local(array, Mutability::Immutable, None);
        indirect.add_local(TypeId(2), Mutability::Immutable, None);
        let call = indirect.add_block();
        indirect.block_mut(call).terminator = push_call(1, 0, array);
        let redefine = indirect.add_block();
        indirect.block_mut(redefine).instructions = vec![Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(TypeId(1), Operand::Copy(TypeId(1), Place::local_only(1))),
        )];
        indirect.block_mut(redefine).terminator = Terminator::Call {
            func: Operand::Copy(TypeId(2), Place::local_only(3)),
            args: Vec::new(),
            destination: Some((Place::local_only(2), 2)),
            target: 2,
            unwind: 2,
            return_type: Some(TypeId(1)),
        };
        let exit = indirect.add_block();
        indirect.block_mut(exit).instructions = vec![
            Instruction::Drop(Place::local_only(2), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        indirect.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut indirect), vec![2]);
        assert_eq!(drop_locals(&indirect), vec![2, 0]);

        let mut branch_result = MirFunction::new();
        branch_result.add_local(array, Mutability::Mutable, Some("م".to_string()));
        branch_result.add_local(array, Mutability::Immutable, None);
        branch_result.add_local(TypeId(0), Mutability::Mutable, None);
        let call = branch_result.add_block();
        branch_result.block_mut(call).terminator = push_call(1, 0, array);
        let push_branch = branch_result.add_block();
        branch_result.block_mut(push_branch).instructions = vec![Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(TypeId(0), Operand::Copy(TypeId(1), Place::local_only(1))),
        )];
        branch_result.block_mut(push_branch).terminator = Terminator::Goto(3);
        let zero_branch = branch_result.add_block();
        branch_result.block_mut(zero_branch).instructions = vec![Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(0))),
        )];
        branch_result.block_mut(zero_branch).terminator = Terminator::Goto(3);
        let exit = branch_result.add_block();
        branch_result.block_mut(exit).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        branch_result.block_mut(exit).terminator = Terminator::Return { value: None };
        assert!(normalize_array_push_aliases(&mut branch_result).is_empty());
        assert_eq!(drop_locals(&branch_result), vec![0]);

        let mut indexed_branch_result = branch_result.clone();
        indexed_branch_result.add_local(array, Mutability::Immutable, Some("other".to_string()));
        indexed_branch_result.add_local(TypeId(2), Mutability::Immutable, None);
        indexed_branch_result.block_mut(3).instructions = vec![
            Instruction::Assign(
                Place::local_only(4),
                Rvalue::Borrow(TypeId(2), BorrowKind::Shared, Place::local_only(3).index(2)),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        assert_eq!(
            normalize_array_push_aliases(&mut indexed_branch_result),
            vec![2]
        );
        assert_eq!(drop_locals(&indexed_branch_result), vec![0]);

        let mut read_branch_result = branch_result.clone();
        read_branch_result.block_mut(3).terminator = Terminator::Call {
            func: Operand::Constant(TypeId(0), Constant::Int(-1)),
            args: vec![Operand::Copy(TypeId(0), Place::local_only(2))],
            destination: None,
            target: 4,
            unwind: 4,
            return_type: None,
        };
        let exit = read_branch_result.add_block();
        read_branch_result.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(
            normalize_array_push_aliases(&mut read_branch_result),
            vec![2]
        );
        assert_eq!(drop_locals(&read_branch_result), vec![0]);
    }

    #[test]
    fn named_destination_borrow_and_unnamed_same_destination_are_distinct() {
        let mut named = MirFunction::new();
        named.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        named.add_local(TypeId(1), Mutability::Immutable, Some("ن".to_string()));
        let call = named.add_block();
        named.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = named.add_block();
        named.block_mut(exit).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        named.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut named), vec![1]);
        assert_eq!(drop_locals(&named), vec![1, 0]);

        let mut borrowed = MirFunction::new();
        borrowed.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        borrowed.add_local(TypeId(1), Mutability::Immutable, None);
        borrowed.add_local(TypeId(2), Mutability::Immutable, None);
        let call = borrowed.add_block();
        borrowed.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = borrowed.add_block();
        borrowed.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Borrow(TypeId(2), BorrowKind::Shared, Place::local_only(1)),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        borrowed.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut borrowed), vec![1]);
        assert_eq!(drop_locals(&borrowed), vec![1, 0]);

        let mut same_destination = MirFunction::new();
        same_destination.add_local(TypeId(1), Mutability::Mutable, None);
        let call = same_destination.add_block();
        same_destination.block_mut(call).terminator = push_call(0, 0, TypeId(1));
        let exit = same_destination.add_block();
        same_destination.block_mut(exit).instructions =
            vec![Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED)];
        same_destination.block_mut(exit).terminator = Terminator::Return { value: None };
        assert!(normalize_array_push_aliases(&mut same_destination).is_empty());
        assert_eq!(drop_locals(&same_destination), vec![0]);

        let mut projected_destination = MirFunction::new();
        projected_destination.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        projected_destination.add_local(TypeId(1), Mutability::Mutable, Some("حاملة".to_string()));
        let call = projected_destination.add_block();
        projected_destination.block_mut(call).terminator = Terminator::Call {
            func: Operand::Constant(TypeId(0), Constant::String("shahin_array_push".to_string())),
            args: vec![
                Operand::Copy(TypeId(1), Place::local_only(0)),
                Operand::Constant(TypeId(0), Constant::Int(30)),
            ],
            destination: Some((Place::local_only(1).with_field(0), 1)),
            target: 1,
            unwind: 1,
            return_type: Some(TypeId(1)),
        };
        let exit = projected_destination.add_block();
        projected_destination.block_mut(exit).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_destination.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(
            normalize_array_push_aliases(&mut projected_destination),
            vec![1]
        );

        let mut projected_borrow = MirFunction::new();
        projected_borrow.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        projected_borrow.add_local(TypeId(1), Mutability::Immutable, None);
        projected_borrow.add_local(TypeId(2), Mutability::Immutable, None);
        let call = projected_borrow.add_block();
        projected_borrow.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = projected_borrow.add_block();
        projected_borrow.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Borrow(
                    TypeId(2),
                    BorrowKind::Shared,
                    Place::local_only(1).with_field(0),
                ),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_borrow.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut projected_borrow), vec![1]);

        let mut projected_dereference = MirFunction::new();
        projected_dereference.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        projected_dereference.add_local(TypeId(1), Mutability::Immutable, None);
        projected_dereference.add_local(TypeId(1), Mutability::Immutable, None);
        let call = projected_dereference.add_block();
        projected_dereference.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = projected_dereference.add_block();
        projected_dereference.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Dereference(TypeId(1), Place::local_only(1).deref()),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_dereference.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(
            normalize_array_push_aliases(&mut projected_dereference),
            vec![1]
        );

        let mut projected_copy = MirFunction::new();
        projected_copy.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        projected_copy.add_local(TypeId(1), Mutability::Immutable, None);
        projected_copy.add_local(TypeId(1), Mutability::Immutable, None);
        let call = projected_copy.add_block();
        projected_copy.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = projected_copy.add_block();
        projected_copy.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(
                    TypeId(1),
                    Operand::Copy(TypeId(1), Place::local_only(1).with_field(0)),
                ),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_copy.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut projected_copy), vec![1]);

        let mut indexed_alias = MirFunction::new();
        indexed_alias.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
        indexed_alias.add_local(TypeId(1), Mutability::Immutable, None);
        indexed_alias.add_local(TypeId(1), Mutability::Immutable, Some("other".to_string()));
        indexed_alias.add_local(TypeId(2), Mutability::Immutable, None);
        let call = indexed_alias.add_block();
        indexed_alias.block_mut(call).terminator = push_call(1, 0, TypeId(1));
        let exit = indexed_alias.add_block();
        indexed_alias.block_mut(exit).instructions = vec![
            Instruction::Assign(
                Place::local_only(3),
                Rvalue::Borrow(TypeId(2), BorrowKind::Shared, Place::local_only(2).index(1)),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        indexed_alias.block_mut(exit).terminator = Terminator::Return { value: None };
        assert_eq!(normalize_array_push_aliases(&mut indexed_alias), vec![1]);
        assert_eq!(drop_locals(&indexed_alias), vec![1, 0]);

        fn alias_base(extra_locals: usize) -> MirFunction {
            let mut func = MirFunction::new();
            func.add_local(TypeId(1), Mutability::Mutable, Some("م".to_string()));
            func.add_local(TypeId(1), Mutability::Immutable, None);
            for _ in 0..extra_locals {
                func.add_local(TypeId(1), Mutability::Immutable, None);
            }
            let call = func.add_block();
            func.block_mut(call).terminator = push_call(1, 0, TypeId(1));
            func.add_block();
            func
        }

        let mut failures = Vec::new();
        let mut check = |name: &str, mut func: MirFunction| {
            let observed = normalize_array_push_aliases(&mut func);
            println!("{name}_observed={observed:?}");
            if observed != vec![1] {
                failures.push(format!("{name}: expected [1], got {observed:?}"));
            }
        };

        let mut virtual_receiver = alias_base(2);
        virtual_receiver.block_mut(1).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::VirtualCall {
                    result_ty: TypeId(1),
                    receiver: Place::local_only(1).with_field(0),
                    vtable: Place::local_only(3),
                    method_index: 0,
                    method_name: "منهج".to_string(),
                    args: Vec::new(),
                },
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        virtual_receiver.block_mut(1).terminator = Terminator::Return { value: None };
        check("virtual_receiver", virtual_receiver);

        let mut virtual_vtable = alias_base(2);
        virtual_vtable.block_mut(1).instructions = vec![
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::VirtualCall {
                    result_ty: TypeId(1),
                    receiver: Place::local_only(3),
                    vtable: Place::local_only(1).with_field(0),
                    method_index: 0,
                    method_name: "منهج".to_string(),
                    args: Vec::new(),
                },
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        virtual_vtable.block_mut(1).terminator = Terminator::Return { value: None };
        check("virtual_vtable", virtual_vtable);

        let mut inline_in = alias_base(0);
        let finish = inline_in.add_block();
        inline_in.block_mut(1).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        inline_in.block_mut(1).terminator = Terminator::InlineAsm {
            template: String::new(),
            operands: vec![InlineAsmOperand::In {
                reg: "rax".to_string(),
                value: Operand::Copy(TypeId(1), Place::local_only(1).with_field(0)),
            }],
            is_volatile: false,
            target: finish,
            unwind: None,
        };
        inline_in.block_mut(finish).terminator = Terminator::Return { value: None };
        check("inline_in", inline_in);

        let mut inline_in_out = alias_base(0);
        let finish = inline_in_out.add_block();
        inline_in_out.block_mut(1).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        inline_in_out.block_mut(1).terminator = Terminator::InlineAsm {
            template: String::new(),
            operands: vec![InlineAsmOperand::InOut {
                reg: "rax".to_string(),
                in_value: Operand::Move(TypeId(1), Place::local_only(1).with_field(0)),
                out_place: Some(Place::local_only(1).with_field(0)),
            }],
            is_volatile: false,
            target: finish,
            unwind: None,
        };
        inline_in_out.block_mut(finish).terminator = Terminator::Return { value: None };
        check("inline_in_out", inline_in_out);

        let mut inline_out = alias_base(0);
        let finish = inline_out.add_block();
        inline_out.block_mut(1).instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        inline_out.block_mut(1).terminator = Terminator::InlineAsm {
            template: String::new(),
            operands: vec![InlineAsmOperand::Out {
                reg: "rax".to_string(),
                place: Some(Place::local_only(1).with_field(0)),
                is_rw: true,
            }],
            is_volatile: false,
            target: finish,
            unwind: None,
        };
        inline_out.block_mut(finish).terminator = Terminator::Return { value: None };
        check("inline_out", inline_out);

        let mut projected_write = alias_base(0);
        projected_write.block_mut(1).instructions = vec![
            Instruction::Assign(
                Place::local_only(1).with_field(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(9))),
            ),
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_write.block_mut(1).terminator = Terminator::Return { value: None };
        check("projected_write", projected_write);

        let mut projected_call_destination = alias_base(0);
        let finish = projected_call_destination.add_block();
        projected_call_destination.block_mut(1).instructions =
            vec![Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED)];
        projected_call_destination.block_mut(1).terminator = Terminator::Call {
            func: Operand::Constant(TypeId(0), Constant::String("مكتبة".to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(1).with_field(0), 1)),
            target: finish,
            unwind: finish,
            return_type: Some(TypeId(1)),
        };
        projected_call_destination.block_mut(finish).terminator =
            Terminator::Return { value: None };
        check("projected_call_destination", projected_call_destination);

        let mut projected_drop = alias_base(0);
        projected_drop.block_mut(1).instructions = vec![
            Instruction::Drop(Place::local_only(1).with_field(0), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        projected_drop.block_mut(1).terminator = Terminator::Return { value: None };
        check("projected_drop", projected_drop);

        let mut explicit_drop = alias_base(0);
        let finish = explicit_drop.add_block();
        explicit_drop.block_mut(1).instructions =
            vec![Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED)];
        explicit_drop.block_mut(1).terminator =
            Terminator::DropAndContinue(Place::local_only(1).with_field(0), finish);
        explicit_drop.block_mut(finish).terminator = Terminator::Return { value: None };
        check("explicit_drop", explicit_drop);

        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

/// The single mapping from an Arabic builtin name to its C-runtime symbol.
///
/// Two tables used to exist: this one (consulted when a function is *defined*, in
/// lower_function) and the sanitized-key table inside get_c_runtime_name
/// (consulted when a function is *called*). They drifted: the array, dict and time
/// entry points were present for definitions and missing for calls, so a call to
/// مصفوفة_عين(م, 0, 7) emitted `call void @w_x645x…` -- a mangled USER name --
/// instead of shahin_array_set, and `llc` failed with
/// `use of undefined value`. Both sides now consult this function first.
pub fn builtin_runtime_name(name: &str) -> Option<&'static str> {
    if let Some(found) = builtin_runtime_name_exact(name) {
        return Some(found);
    }
    // The lexer folds Arabic variants inside identifiers (`أ|إ|آ→ا`, `ة→ه`,
    // `ى→ي`; see lexer.rs `normalize_char`), while this table is written with
    // canonical spellings. Fold the input on both axes so a call and a
    // definition agree whichever spelling arrives.
    let mut folded = String::with_capacity(name.len());
    for c in name.chars() {
        folded.push(match c {
            '\u{0623}' | '\u{0625}' | '\u{0622}' => '\u{0627}',
            '\u{0647}' => '\u{0629}',
            '\u{0649}' => '\u{064a}',
            other => other,
        });
    }
    if folded != name {
        return builtin_runtime_name_exact(&folded);
    }
    None
}

/// Recognises an explicitly named program entry point.
///
/// The bare spelling (`رئيسية`) is accepted alongside the definite-article
/// form (`الرئيسية`), with either `ة` or `ه` as the final letter: both occur
/// in practice and the two lowering paths normalise names differently. This is
/// the single source of truth for entry selection so the entry flag here and
/// the `shahin_main` runtime alias in `builtin_runtime_name_exact` cannot
/// drift apart.
fn is_entry_function_name(name: &str) -> bool {
    matches!(
        name,
        "الرئيسيه" | "الرئيسية" | "رئيسيه" | "رئيسية" | "main" | "Main" | "MAIN"
    )
}

pub fn builtin_runtime_name_exact(name: &str) -> Option<&'static str> {
    match name {
        n if is_entry_function_name(n) => Some("shahin_main"),
        "اطبع_عدد" => Some("print_i64"),
        "اطبع_عشري" => Some("print_double"),
        "اطبع_نص" => Some("print_str"),
        "حجز" | "خصص_ذاكرة" => Some("shahin_malloc"),
        // Stdlib memory API (`src/stdlib/ذاكرة.sha`): the declared externs are
        // the documented acquire/release entry points, backed by the runtime
        // allocator. Without this alias the declaration sanitised to a mangled
        // user symbol and the link step failed on every program using it.
        // The lexer-normalised spellings (`ذاكره_…`, bare alef) are listed
        // explicitly because the table cannot recover the dropped hamza.
        "ذاكرة_احصل" | "ذاكره_احصل" => Some("shahin_malloc"),
        "ذاكرة_أرجع" | "ذاكرة_ارجع" | "ذاكره_ارجع" => {
            Some("shahin_free")
        }
        "تحرير" | "حرر_ذاكرة" | "حرر_ذاكره" | "نص_حرر" => {
            Some("shahin_free")
        }
        "نسخ_ذاكرة" | "نسخ_ذاكره" => Some("shahin_copy_memory"),
        // Memory API entry points whose declared argument order differs from
        // or has no counterpart in the C runtime. Each has a dedicated runtime
        // symbol so the source semantics are preserved verbatim:
        //   ذاكرة_انسخ(من, إلى, حجم)  -> shahin_memory_copy(src, dest, size)
        //   ذاكرة_إعادة(مؤشر, حجم)    -> shahin_realloc(ptr, size)
        //   ذاكرة_امحح(مؤشر, حجم)     -> shahin_zero_memory(ptr, size)
        //   ذاكرة_قارن(أ, ب, حجم)     -> shahin_memory_equal(a, b, size)
        "ذاكرة_انسخ" | "ذاكره_انسخ" => Some("shahin_memory_copy"),
        "ذاكرة_إعادة" | "ذاكرة_اعادة" | "ذاكره_اعاده" => {
            Some("shahin_realloc")
        }
        "ذاكرة_امحح" | "ذاكره_امحح" => Some("shahin_zero_memory"),
        "ذاكرة_قارن" | "ذاكره_قارن" => Some("shahin_memory_equal"),
        "اكتب_ملف" => Some("shahin_file_write"),
        "اقرأ_ملف" => Some("shahin_file_read"),
        "هل_الملف_موجود" => Some("shahin_file_exists"),
        "ملف_موجود" => Some("shahin_file_exists_path"),
        "مجلد_موجود" => Some("shahin_dir_exists"),
        "_يوجد_ملف_c" => Some("shahin_file_exists_path"),
        "_يوجد_مجلد_c" => Some("shahin_dir_exists_c"),
        "_احذف_ملف_c" => Some("shahin_file_delete_c"),
        "_انشئ_مجلد_c" => Some("shahin_dir_create_c"),
        "_احصل_مسار_حالي_c" => Some("shahin_current_dir"),
        "_اكتب_كامل_c" => Some("shahin_file_write_all_bytes"),
        "وقت_الحالي" => Some("shahin_get_time"),
        "طول_نص" => Some("shahin_strlen"),
        "ربط_نصوص" => Some("shahin_string_concat"),
        "عدد_إلى_نص" | "عدد_الي_نص" | "عدد_الى_نص" => {
            Some("shahin_number_to_string")
        }
        "نص_ابحث" => Some("shahin_string_find"),
        "استبدال_نص" => Some("shahin_string_replace"),
        "نص_فرعي" => Some("shahin_string_substring"),
        "نص_فارغ" => Some("shahin_string_empty"),
        "نص_إلى_عدد" => Some("shahin_string_to_number"),
        "نص_إلى_عشري" | "نص_الي_عشري" => Some("shahin_string_to_double"),
        "مقارنة_نصوص" | "مقارنه_نصوص" => Some("shahin_str_compare"),
        "نص_نسخ" => Some("shahin_str_copy"),
        "حرف_إلى_نص" | "حرف_الي_نص" | "حرف_الى_نص" => {
            Some("shahin_char_to_string")
        }
        "حرف_في_موضع" => Some("shahin_char_at"),
        "نص_دمج" => Some("shahin_str_merge"),
        "حجم_هيكل" => Some("shahin_struct_size"),
        "حجم_نوع" => Some("shahin_type_size"),
        "مصفوفة_جديدة" | "مصفوفه_جديده" => Some("shahin_array_new"),
        "مصفوفة_احصل" | "مصفوفه_احصل" => Some("shahin_array_get"),
        "مصفوفة_عين" | "مصفوفه_عين" => Some("shahin_array_set"),
        "مصفوفة_طول" | "مصفوفه_طول" => Some("shahin_array_length"),
        "مصفوفة_كبر" | "مصفوفه_كبر" => Some("shahin_array_grow"),
        "مصفوفة_أضف" | "مصفوفه_اضف" => Some("shahin_array_push"),
        "مصفوفة_أضف_نقل" | "مصفوفه_اضف_نقل" | "مصفوفة_اضف_نقل" => {
            Some("shahin_array_push_move")
        }
        "مصفوفة_أزل" | "مصفوفه_ازل" => Some("shahin_array_remove_at"),
        "مصفوفة_أدرج" | "مصفوفه_ادرج" => Some("shahin_array_insert_at"),
        "مصفوفة_حرر" | "مصفوفه_حرر" => Some("shahin_array_free"),
        "مصفوفة_مرجع" | "مصفوفه_مرجع" => Some("shahin_array_element_handle"),
        "مصفوفة_أضف_نص" | "مصفوفه_اضف_نص" | "مصفوفة_اضف_نص" => {
            Some("shahin_array_push_move")
        }
        "مصفوفة_عكس" | "مصفوفه_عكس" => Some("shahin_array_reverse"),
        "مصفوفة_دور" | "مصفوفه_دور" => Some("shahin_array_rotate_left"),
        "مصفوفة_رتب" | "مصفوفه_رتب" => Some("shahin_array_sort"),
        "مصفوفة_ابحث" | "مصفوفه_ابحث" => Some("shahin_array_index_of"),
        // B20 (D67): the 2D entry points. Without these aliases a 2D call
        // sanitised to a mangled USER symbol and never reached the runtime
        // declaration, exactly the drift the 1D table was repaired for.
        "مصفوفة_ثنائية_جديدة" | "مصفوفه_ثنائيه_جديده" => {
            Some("shahin_array2d_new")
        }
        "مصفوفة_ثنائية_عيّن" | "مصفوفه_ثنائيه_عيّن" => {
            Some("shahin_array2d_set")
        }
        "مصفوفة_ثنائية_احصل" | "مصفوفه_ثنائيه_احصل" => {
            Some("shahin_array2d_get")
        }
        "مصفوفة_ثنائية_صفوف" | "مصفوفه_ثنائيه_صفوف" => {
            Some("shahin_array2d_rows")
        }
        "مصفوفة_ثنائية_أعمدة" | "مصفوفه_ثنائيه_اعمده" => {
            Some("shahin_array2d_cols")
        }
        "مصفوفة_ثنائية_حرر" | "مصفوفه_ثنائيه_حرر" => {
            Some("shahin_array2d_free")
        }
        "أظهر_خطأ" => Some("shahin_show_error"),
        // Dictionary functions
        "قاموس_جديد" => Some("shahin_dict_new"),
        "قاموس_أضف" => Some("shahin_dict_add"),
        "قاموس_احصل" => Some("shahin_dict_get"),
        "قاموس_موجود" => Some("shahin_dict_contains"),
        "قاموس_احذف" => Some("shahin_dict_delete"),
        "قاموس_عدد" => Some("shahin_dict_count"),
        // Math functions. The short Arabic names are the public builtin
        // spellings registered in builtin_registry.rs; the prefixed forms
        // remain supported as explicit aliases.
        "جيب" | "رياضيات_جيب" => Some("shahin_math_sin"),
        "جيب_تمام" | "رياضيات_تجيب" | "رياضيات_جيب_تمام" => {
            Some("shahin_math_cos")
        }
        "رياضيات_تجيب_تمام" => Some("shahin_math_acos"),
        "ظل" | "رياضيات_ظل" => Some("shahin_math_tan"),
        "جذر" | "رياضيات_جذر" => Some("shahin_math_sqrt"),
        "مطلق" | "رياضيات_مطلق" => Some("shahin_math_abs"),
        "اس" | "رياضيات_اس" | "رياضيات_أس" => Some("shahin_math_pow"),
        "رياضيات_تقريب" => Some("shahin_math_round"),
        "رياضيات_ادني" | "رياضيات_أدنى" => Some("shahin_math_floor"),
        "رياضيات_اقصي" | "رياضيات_أقصى" => Some("shahin_math_ceil"),
        // Random functions
        "عشوائي_بذره" | "عشوائي_بذرة" => Some("shahin_random_seed"),
        "عشوائي_عشري" => Some("shahin_random_float"),
        "عشوائي_صحيح" => Some("shahin_random_int"),
        // Time functions
        "وقت_حالي_ملي" => Some("shahin_get_time_ms"),
        "وقت_نوم" => Some("shahin_time_sleep"),
        "وقت_نص" => Some("shahin_time_to_text"),
        "وقت_نص_ISO" => Some("shahin_time_to_iso8601"),
        "وقت_سنة" => Some("shahin_time_year"),
        "وقت_شهر" => Some("shahin_time_month"),
        "وقت_يوم" => Some("shahin_time_day"),
        "وقت_ساعة" => Some("shahin_time_hour"),
        "وقت_دقيقة" => Some("shahin_time_minute"),
        "وقت_ثانية" => Some("shahin_time_second"),
        "قياس_وقت_بداية" => Some("shahin_time_mark_start"),
        "قياس_وقت_نهاية" => Some("shahin_time_mark_end"),
        "نص_يبدأ_ب" => Some("shahin_str_starts_with"),
        "نص_ينتهي_ب" => Some("shahin_str_ends_with"),
        "نص_ابحث_من" => Some("shahin_str_find_from"),
        "استبدال_كل" => Some("shahin_str_replace_all"),
        "نص_كرر" => Some("shahin_str_repeat"),
        "نص_تقسيم" => Some("shahin_str_split"),
        "نص_فاصل_إلى_أرقام" => Some("shahin_str_split_numbers"),
        "عشري_إلى_نص" => Some("shahin_double_to_text"),
        "نص_أكبر" => Some("shahin_str_upper"),
        "نص_أصغر" => Some("shahin_str_lower"),
        "نص_عكس_حالة" => Some("shahin_str_swap_case"),
        "نص_قص_بادئ" => Some("shahin_str_trim_left"),
        "نص_قص_نهاية" => Some("shahin_str_trim_right"),
        "نص_قص" => Some("shahin_str_trim"),
        "مؤشر_من" => Some("shahin_ptr_from_number"),
        "نظام_عدد_وسائط" => Some("shahin_argc"),
        "نظام_وسيط" => Some("shahin_argv"),
        "_اقرا_كامل_c" | "_اقرأ_كامل_c" => Some("shahin_file_read_all"),
        "مؤشر_إلى_عدد" => Some("shahin_ptr_to_number"),
        "عشوائي_حرف" => Some("shahin_random_char"),
        "مؤشر_احصل" => Some("shahin_ptr_read"),
        "مؤشر_عين" => Some("shahin_ptr_write"),
        "رياضيات_لوغاريتم" => Some("shahin_math_log"),
        "رياضيات_لوغاريتم_عشرى" => Some("shahin_math_log10"),
        "رياضيات_تربيع" => Some("shahin_math_square"),
        "رياضيات_مكعب" => Some("shahin_math_cube"),
        "رياضيات_واقعى" => Some("shahin_math_trunc"),
        "رياضيات_عدد_صحيح" => Some("shahin_math_is_integer"),
        "رياضيات_تقريب_أسفل" => Some("shahin_math_floor"),
        "رياضيات_تقريب_أعلا" => Some("shahin_math_ceil"),
        "رياضيات_اي" => Some("shahin_math_e"),
        "رياضيات_أس_عشرى" => Some("shahin_math_pow_int"),
        "رياضيات_بي" => Some("shahin_math_pi"),
        "رياضيات_عشرى" => Some("shahin_i64_to_double"),
        "رياضيات_عشرى_دقيق" => Some("shahin_i64_to_double_precise"),
        "رياضيات_لوغاريتم_أسس" => Some("shahin_math_log_base"),
        "وقت_سنه" => Some("shahin_time_year"),
        "وقت_ساعه" => Some("shahin_time_hour"),
        "وقت_دقيقه" => Some("shahin_time_minute"),
        "وقت_ثانيه" => Some("shahin_time_second"),
        "قياس_وقت_بدايه" => Some("shahin_time_mark_start"),
        "قياس_وقت_نهايه" => Some("shahin_time_mark_end"),
        "نص_يبدا_ب" => Some("shahin_str_starts_with"),
        "نص_فاصل_الي_ارقام" => Some("shahin_str_split_numbers"),
        "عشري_الي_نص" => Some("shahin_double_to_text"),
        "نص_اكبر" => Some("shahin_str_upper"),
        "نص_اصغر" => Some("shahin_str_lower"),
        "نص_عكس_حاله" => Some("shahin_str_swap_case"),
        "نص_قص_نهايه" => Some("shahin_str_trim_right"),
        "مؤشر_الي_عدد" => Some("shahin_ptr_to_number"),
        "رياضيات_لوغاريتم_عشري" => Some("shahin_math_log10"),
        "رياضيات_واقعي" => Some("shahin_math_trunc"),
        "رياضيات_تقريب_اسفل" => Some("shahin_math_floor"),
        "رياضيات_تقريب_اعلا" => Some("shahin_math_ceil"),
        "رياضيات_اس_عشري" => Some("shahin_math_pow_int"),
        "رياضيات_عشري" => Some("shahin_i64_to_double"),
        "رياضيات_عشري_دقيق" => Some("shahin_i64_to_double_precise"),
        "رياضيات_لوغاريتم_اسس" => Some("shahin_math_log_base"),
        // P2/S2: UTF-8 glob pattern matching
        "نص_يوافق" => Some("shahin_str_match"),
        // P2/S3: Full file I/O (generation-checked opaque handles & UTF-8 paths)
        "ملف_افتح" => Some("shahin_file_open"),
        "_فتح_ملف_c" => Some("shahin_file_open_mode"),
        "_إغلاق_ملف_c" | "_اغلاق_ملف_c" | "ملف_أغلق" | "ملف_اغلق" => {
            Some("shahin_file_close")
        }
        "_اقرأ_سطر_c" | "_اقرا_سطر_c" | "ملف_اقرأ_سطر" | "ملف_اقرا_سطر" => {
            Some("shahin_file_read_line")
        }
        "_اكتب_c" => Some("shahin_file_write_handle"),
        "ملف_اكتب" => Some("shahin_file_write_text"),
        "ملف_اقرأ_كامل" | "ملف_اقرا_كامل" => Some("shahin_file_read_all"),
        "ملف_اكتب_كامل" => Some("shahin_file_write_all"),
        "ملف_احذف" => Some("shahin_file_delete"),
        "مجلد_أنشئ" | "مجلد_انشئ" => Some("shahin_dir_create"),
        "مسار_التشغيل_الحالي" | "نظام_مسار_العمل" => Some("shahin_current_dir"),
        "ملف_الحجم" => Some("shahin_file_size"),
        // P2/S3: OS info and UTF-8 environment variables
        "نظام_اسم" => Some("shahin_os_name"),
        "نظام_متغير_البيئة" | "نظام_متغير_البيئه" => Some("shahin_env_get"),
        "نظام_عيّن_متغير" | "نظام_عين_متغير" => Some("shahin_env_set"),
        "نظام_احذف_متغير" => Some("shahin_env_remove"),
        // P2/S4: Compact UTF-8 JSON runtime
        "جيسون_حلل" => Some("shahin_json_parse"),
        "جيسون_نص" => Some("shahin_json_stringify"),
        "جيسون_عدد" => Some("shahin_json_number"),
        "جيسون_عشري" => Some("shahin_json_double"),
        "جيسون_منطقي" => Some("shahin_json_bool"),
        "جيسون_فارغ" => Some("shahin_json_null"),
        "جيسون_نص_قيمة" | "جيسون_نص_قيمه" => Some("shahin_json_string"),
        "جيسون_مصفوفة_جديدة" | "جيسون_مصفوفه_جديده" => {
            Some("shahin_json_array_new")
        }
        "جيسون_مصفوفة_أضف" | "جيسون_مصفوفه_اضف" => {
            Some("shahin_json_array_push")
        }
        "جيسون_مصفوفة_طول" | "جيسون_مصفوفه_طول" => {
            Some("shahin_json_array_len")
        }
        "جيسون_مصفوفة_احصل" | "جيسون_مصفوفه_احصل" => {
            Some("shahin_json_array_get")
        }
        "جيسون_كائن_جديد" => Some("shahin_json_object_new"),
        "جيسون_كائن_أضف" | "جيسون_كائن_اضف" => {
            Some("shahin_json_object_set")
        }
        "جيسون_احصل_نوع" => Some("shahin_json_get_type"),
        "جيسون_احصل_عدد" => Some("shahin_json_get_number"),
        "جيسون_عدد_صحيح" => Some("shahin_json_is_integer"),
        "جيسون_احصل_نص" => Some("shahin_json_get_string"),
        "جيسون_احصل_كائن" => Some("shahin_json_object_get"),
        "جيسون_كائن_موجود" => Some("shahin_json_object_has"),
        "جيسون_حذف" => Some("shahin_json_free"),
        // P3/F2: Generation-checked TCP networking
        "شبكة_استمع" | "شبكه_استمع" => Some("shahin_tcp_listen"),
        "شبكة_منفذ" | "شبكه_منفذ" => Some("shahin_tcp_local_port"),
        "شبكة_اقبل" | "شبكه_اقبل" => Some("shahin_tcp_accept"),
        "شبكة_وصل" | "شبكه_وصل" => Some("shahin_tcp_connect"),
        "شبكة_أرسل" | "شبكه_ارسل" => Some("shahin_tcp_send"),
        "شبكة_استقبل" | "شبكه_استقبل" => Some("shahin_tcp_recv"),
        "شبكة_أغلق" | "شبكه_اغلق" => Some("shahin_tcp_close"),
        // P3/F3: Safe synchronization primitives & thread metadata
        "قفل_عدد_جديد" => Some("shahin_mutex_new"),
        "قفل_عدد_عين" => Some("shahin_mutex_set"),
        "قفل_عدد_احصل" => Some("shahin_mutex_get"),
        "قفل_عدد_أضف" | "قفل_عدد_اضف" => Some("shahin_mutex_add"),
        "قفل_عدد_حرر" => Some("shahin_mutex_free"),
        "خيط_عدد" => Some("shahin_cpu_count"),
        "خيط_معرف" => Some("shahin_thread_id"),
        "شبكة_مهلة" | "شبكه_مهله" => Some("shahin_tcp_set_timeout"),
        "قناة_عدد_جديدة" | "قناه_عدد_جديده" => Some("shahin_channel_new"),
        "قناة_عدد_أرسل" | "قناه_عدد_ارسل" => Some("shahin_channel_send"),
        "قناة_عدد_استقبل" | "قناه_عدد_استقبل" => {
            Some("shahin_channel_recv")
        }
        "قناة_عدد_طول" | "قناه_عدد_طول" => Some("shahin_channel_len"),
        "قناة_عدد_أغلق" | "قناه_عدد_اغلق" => Some("shahin_channel_close"),
        "قناة_عدد_حرر" | "قناه_عدد_حرر" => Some("shahin_channel_free"),
        "خيط_اختبار_تزامن" => Some("shahin_thread_contention_test"),
        // P3/F2: Real OS threads
        "خيط_شغّل" => Some("shahin_thread_spawn"),
        "خيط_انتظر" => Some("shahin_thread_join"),
        // P3/F3: Ownership-guarded mutable cell
        "خليه_ملكيه_جديده" => Some("shahin_owned_cell_new"),
        "خليه_ملكيه_اقفل" => Some("shahin_owned_cell_lock"),
        "خليه_ملكيه_اقفل_محاوله" => Some("shahin_owned_cell_try_lock"),
        "خليه_ملكيه_اقرا" => Some("shahin_owned_cell_read"),
        "خليه_ملكيه_اكتب" => Some("shahin_owned_cell_write"),
        "خليه_ملكيه_اضف" => Some("shahin_owned_cell_add"),
        "خليه_ملكيه_افتح" => Some("shahin_owned_cell_unlock"),
        "خليه_ملكيه_حرر" => Some("shahin_owned_cell_release"),
        "خليه_ملكيه_صالحه" => Some("shahin_owned_cell_valid"),
        _ => None,
    }
}

#[cfg(test)]
mod builtin_runtime_alias_tests {
    use super::builtin_runtime_name;

    #[test]
    fn registered_short_math_builtins_resolve_to_runtime_symbols() {
        let cases = [
            ("جيب", "shahin_math_sin"),
            ("جيب_تمام", "shahin_math_cos"),
            ("ظل", "shahin_math_tan"),
            ("جذر", "shahin_math_sqrt"),
            ("اس", "shahin_math_pow"),
        ];

        for (source_name, runtime_name) in cases {
            assert_eq!(
                builtin_runtime_name(source_name),
                Some(runtime_name),
                "registered builtin {source_name} must have a runtime mapping"
            );
        }
    }

    #[test]
    fn prefixed_math_aliases_remain_supported() {
        let cases = [
            ("رياضيات_جيب", "shahin_math_sin"),
            ("رياضيات_تجيب", "shahin_math_cos"),
            ("رياضيات_جيب_تمام", "shahin_math_cos"),
            ("رياضيات_تجيب_تمام", "shahin_math_acos"),
            ("رياضيات_ظل", "shahin_math_tan"),
            ("رياضيات_جذر", "shahin_math_sqrt"),
            ("رياضيات_اس", "shahin_math_pow"),
            ("رياضيات_أس", "shahin_math_pow"),
        ];

        for (source_name, runtime_name) in cases {
            assert_eq!(
                builtin_runtime_name(source_name),
                Some(runtime_name),
                "explicit alias {source_name} must remain supported"
            );
        }
    }
}
