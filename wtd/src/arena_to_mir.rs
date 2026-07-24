use std::collections::HashMap;
use crate::mir::TypeId;
use crate::ast_arena::{LoopKind, Node};
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::mir::*;
use crate::semantic::ShahinType;
use crate::type_context::TypeContext;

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
    concrete_types: Vec<ShahinType>,
}

pub struct ArenaToMir {
    var_map_stack: Vec<HashMap<SymbolId, LocalId>>,
    /// Maps variable names to their TypeId (for type-aware MIR generation)
    var_type_map: HashMap<SymbolId, TypeId>,
    loop_stack: Vec<LoopContext>,
    next_local_id: usize,
    pool: *const InternPool,
    number_type: Option<TypeId>,
    /// Shared TypeContext — populated during lowering with struct types etc.
    pub type_context: TypeContext,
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
    required_instantiations: Vec<RequiredInstantiation>,
    /// Maps (fn_name, concrete_types) → mangled name (Phase C)
    // specialized_names: not yet needed as a HashMap — computed on the fly
    /// Current type parameter mapping during specialization (Phase D)
    /// Maps TypeVar ID → concrete ShahinType during monomorphization.
    current_type_mapping: HashMap<usize, ShahinType>,
    /// Instantiated struct types from the arena path
    #[allow(dead_code)]
    instantiated_struct_types_map: HashMap<String, TypeId>,
    /// Closure function counter (for generating unique closure names)
    closure_counter: usize,
    /// Closure functions collected during lowering
    pub closure_functions: Vec<MirFunction>,
}

impl ArenaToMir {
    pub fn new(pool: &InternPool) -> Self {
        ArenaToMir {
            var_map_stack: vec![HashMap::new()],
            var_type_map: HashMap::new(),
            loop_stack: Vec::new(),
            next_local_id: 0,
            pool: pool as *const InternPool,
            number_type: None,
            type_context: TypeContext::new(),
            struct_names: HashMap::new(),
            method_return_types: HashMap::new(),
            fn_return_types: HashMap::new(),
            method_receiver_kinds: HashMap::new(),
            sem_to_mir: HashMap::new(),
            generic_fn_templates: HashMap::new(),
            generic_method_templates: HashMap::new(),
            required_instantiations: Vec::new(),
            current_type_mapping: HashMap::new(),
            instantiated_struct_types_map: HashMap::new(),
            closure_counter: 0,
            closure_functions: Vec::new(),
        }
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
            crate::semantic_arena::ArenaTypeKind::Future(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);
                ShahinType::Future(Box::new(mapped))
            }
            crate::semantic_arena::ArenaTypeKind::Array(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);
                ShahinType::Array(Box::new(mapped))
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
            crate::semantic_arena::ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    fn number_type(&self) -> TypeId {
        self.number_type.expect("init_primitive_types must be called from generate_mir before number_type is used")
    }

    /// Initialize primitive TypeIds from SemanticArena.
    /// A2.3.6: No intern_type() calls — Arena TypeId IS the MIR TypeId.
    fn init_primitive_types(&mut self, semantic: &crate::semantic_arena::SemanticArena) {
        // Capture number_type for MIR fallback uses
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

    fn sym_str(&self, sym: SymbolId) -> String {
        self.pool().get(sym).to_string()
    }

    fn pool_str_intern(&self, s: &str) -> SymbolId {
        unsafe { &mut *(self.pool as *mut InternPool) }.intern(s)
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

    // TODO(C1):
    // Temporary compatibility wrapper.
    // Remove after all lowering sites use fresh_local_typed().
    fn fresh_local(&mut self, mir: &mut MirFunction) -> LocalId {
        mir.fallback_locals_count += 1;
        let id = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(self.number_type(), Mutability::Immutable, None);
        id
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
                    let types = self.type_context.types();
                    let needs_drop = if (decl.ty.0) < types.len() {
                        Self::type_needs_drop_static(&types[decl.ty.0])
                    } else {
                        false
                    };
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
            ShahinType::Str | ShahinType::Array(_) => true,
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
        let types = self.type_context.types();
        if local.ty.0 >= types.len() {
            return None;
        }
        let mut ty = types[local.ty.0].clone();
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
                let types = self.type_context.types();
                if local.ty.0 < types.len() {
                    let mut ty = types[local.ty.0].clone();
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
                if let Some(ty) = self.type_context.lookup(local.ty) {
                    if let ShahinType::Ref(inner, _) = ty {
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
            let types = self.type_context.types();
            if local.ty.0 < types.len() {
                let ty = &types[local.ty.0];
                match ty {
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
        semantic.struct_name(arena_type_id, unsafe { &*self.pool })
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
        let mut total_fallback = 0;

        for f in fns {
            total_typed += f.typed_locals_count;
            total_fallback += f.fallback_locals_count;
            for local in &f.locals {
                if let Some(ty) = self.type_context.lookup(local.ty) {
                    match ty {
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

        let total = total_typed + total_fallback;
        println!("\n--- MIR Locals Metrics ---");
        println!("Total locals created: {}", total);
        println!("  typed:    {}", total_typed);
        println!("  fallback: {}", total_fallback);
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
                        match self.lower_function(arena, semantic, *name, params, *body) {
                            Ok(mir_fn) => functions.push(mir_fn),
                            Err(e) => errors.push(e),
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
                    let struct_name = raw_struct_name.replace('\u{0647}', "\u{0629}");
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
                            if generics.is_empty() {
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
                _ => {}
            }
        }

        // Phase 3: collect required instantiations from SemanticArena
        for (fn_name, concrete_type_names) in &semantic.instantiation_requests {
            let concrete_types: Vec<ShahinType> = concrete_type_names.iter()
                .filter_map(|name| {
                    Some(match name.as_str() {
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
                        _ => return None,
                    })
                })
                .collect();
            if concrete_types.len() == concrete_type_names.len() {
                self.required_instantiations.push(RequiredInstantiation {
                    fn_key: fn_name.clone(),
                    concrete_types,
                });
            } else {
                errors.push(format!("Could not resolve concrete types for generic call: {}", fn_name));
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

        // Phase 5: Monomorphization — lower specialized generic functions
        if !self.required_instantiations.is_empty() {
            let insts = std::mem::take(&mut self.required_instantiations);
            for inst in &insts {
                // Build TypeVar ID → concrete ShahinType mapping using GenericParamInfo
                let type_mapping = self.build_typevar_mapping(semantic, &inst.fn_key, &inst.concrete_types);

                if let Some((params, body, orig_name)) = self.generic_fn_templates.get(&inst.fn_key).map(|t| (t.params.clone(), t.body, t.original_name)) {
                    // Save old mapping and install new one
                    let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);

                    // Generate mangled name for the specialized function
                    let mangled_name = self.mangle_name(&inst.fn_key, &inst.concrete_types);

                    // Lower the specialized function using original name for return type lookup
                    match self.lower_function(arena, semantic, orig_name, &params, body) {
                        Ok(mut mir_fn) => {
                            mir_fn.name = Some(mangled_name);
                            functions.push(mir_fn);
                        }
                        Err(e) => errors.push(e),
                    }

                    // Restore old mapping
                    self.current_type_mapping = old_mapping;
                } else if let Some((struct_name, method_name, params, body)) = self.generic_method_templates.get(&inst.fn_key).map(|t| {
                    (t.struct_name.clone(), t.name, t.params.clone(), t.body)
                }) {
                    let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);
                    let mangled_name = self.mangle_name(&inst.fn_key, &inst.concrete_types);

                    match self.lower_method(arena, semantic, &struct_name, method_name, &params, body, &mangled_name) {
                        Ok(mut mir_fn) => {
                            mir_fn.name = Some(mangled_name);
                            functions.push(mir_fn);
                        }
                        Err(e) => errors.push(e),
                    }

                    self.current_type_mapping = old_mapping;
                } else {
                    errors.push(format!("No generic template found for: {}", inst.fn_key));
                }
            }
        }

        functions.extend(self.closure_functions.drain(..));

        (functions, errors)
    }

    /// Mangle a function name with its concrete type parameters.
    fn mangle_name(&self, fn_key: &str, types: &[ShahinType]) -> String {
        let suffix: Vec<String> = types.iter().map(|t| self.shahin_type_encoding(t)).collect();
        format!("{}__{}", fn_key, suffix.join("_"))
    }

    /// Build a TypeVar ID → ShahinType mapping from GenericParamInfo + concrete types.
    fn build_typevar_mapping(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_key: &str,
        concrete_types: &[ShahinType],
    ) -> HashMap<usize, ShahinType> {
        let mut mapping = HashMap::new();
        if let Some(params) = semantic.lookup_generic_function_legacy(fn_key) {
            for (i, param) in params.iter().enumerate() {
                {
                    let var_id = param.type_var;
                    if let Some(concrete) = concrete_types.get(i) {
                        mapping.insert(var_id, concrete.clone());
                    }
                }
            }
        }
        mapping
    }

    /// Short encoding of a ShahinType for mangling.
    fn shahin_type_encoding(&self, t: &ShahinType) -> String {
        match t {
            ShahinType::Number => "ad".to_string(),
            ShahinType::Float => "am".to_string(),
            ShahinType::Int32 => "s32".to_string(),
            ShahinType::Int64 => "ad".to_string(),
            ShahinType::Float32 => "am32".to_string(),
            ShahinType::Float64 => "am64".to_string(),
            ShahinType::Boolean => "mn".to_string(),
            ShahinType::Char => "hr".to_string(),
            ShahinType::Byte => "byt".to_string(),
            ShahinType::Str => "ns".to_string(),
            ShahinType::Void => "kha".to_string(),
            _ => "unk".to_string(),
        }
    }

    /// Register a struct type by reference from SemanticArena.
    /// No longer builds ShahinType::Struct from AST — queries the canonical identity.
    fn register_struct_type(
        &mut self,
        _arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, name: SymbolId, _fields: &[NodeId]) {
        let struct_name = self.sym_str(name);
        if let Some(sem_tid) = semantic.lookup_type_id_by_name(&struct_name, self.pool()) {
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
        if let Some(sem_tid) = semantic.lookup_type_id_by_name(&enum_name, self.pool()) {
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
        if let Some(type_id) = self.type_context.lookup_by_name(enum_name) {
            if let Some(ShahinType::Enum(_, variants)) = self.type_context.lookup(type_id) {
                for v in variants {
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
        let enum_type_id = self.type_context.lookup_by_name(enum_name)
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

    /// Register methods from an impl block for return type lookup.
    /// Uses SemanticArena return type info instead of string matching.
    fn register_impl_methods(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, type_name: NodeId, methods: &[NodeId]) {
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
            .and_then(|ret_type_id| self.type_context.lookup(*ret_type_id))
            .map_or(false, |shahin_ty| matches!(shahin_ty, ShahinType::Struct(_, _)));
        let is_main = matches!(func_name.as_str(), "الرئيسيه" | "الرئيسية" | "main" | "Main" | "MAIN");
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
                            let struct_tid = semantic.lookup_type_id_by_name(&sn, self.pool())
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
                            self.number_type()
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
            .and_then(|ret_type_id| self.type_context.lookup(*ret_type_id))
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
                        // Get struct TypeId from SemanticArena (or fallback for tests)
                        let struct_tid = semantic.lookup_type_id_by_name(struct_name, self.pool())
                            .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                            .unwrap_or(TypeId(0)); // Fallback to Void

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
                    self.fresh_local(mir)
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
            Node::ForStatement { variable, iterable, end, body, .. } => {
                let ident = match arena.get(*variable) {
                    Node::Identifier { name, .. } => *name,
                    _ => return block,
                };
                let var_local = self.fresh_local(mir);
                self.define_var(ident, var_local);
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::StorageLive(var_local));

                let (start_op, block) = self.lower_expression(arena, semantic, *iterable, mir, block);
                let start_place = Place::Local { local: var_local, projection: vec![] };
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::Assign(start_place.clone(), Rvalue::Use(self.number_type(), start_op)));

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

                let (end_op, cond_block) = self.lower_expression(arena, semantic, *end, mir, cond_block);
                let le_local = self.fresh_local(mir);
                let le_place = Place::Local { local: le_local, projection: vec![] };
                let b = mir.block_mut(cond_block);
                b.push_instruction(Instruction::Assign(
                    le_place.clone(),
                    Rvalue::BinaryOp(self.number_type(), BinaryOp::Le, Operand::Copy(self.number_type(), start_place.clone()), end_op),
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
                self.exit_scope();

                let one_local = self.fresh_local(mir);
                let one_place = Place::Local { local: one_local, projection: vec![] };
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(
                    one_place.clone(),
                    Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(1))),
                ));
                let add_local = self.fresh_local(mir);
                let add_place = Place::Local { local: add_local, projection: vec![] };
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(
                    add_place.clone(),
                    Rvalue::BinaryOp(self.number_type(), BinaryOp::Add, Operand::Copy(self.number_type(), start_place.clone()), Operand::Copy(self.number_type(), one_place)),
                ));
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(start_place.clone(), Rvalue::Use(self.number_type(), Operand::Copy(self.number_type(), add_place))));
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
                    self.fresh_local(mir)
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
                            let local_id = self.fresh_local(mir);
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
                    "أو" | "||" => BinaryOp::Or,
                    _ => return (Operand::Constant(self.number_type(), Constant::Int(0)), block),
                };
                // C1: Use semantic type for binary expression result
                let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local(mir)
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
                        self.fresh_local(mir)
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
                        self.fresh_local(mir)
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
                            let local_id2 = self.fresh_local(mir);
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
                let struct_type_id = if struct_name.contains('<') {
                    if let Some(sem_tid) = semantic.lookup_type_id_by_name(&struct_name, self.pool()) {
                        self.mir_type_id_of(semantic, sem_tid)
                    } else {
                        self.number_type()
                    }
                } else {
                    self.type_context.lookup_by_name(&struct_name)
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
                    if let Some(type_id) = self.type_context.lookup_by_name(&obj_str) {
                        if let Some(ShahinType::Enum(_, _)) = self.type_context.lookup(type_id) {
                            return self.lower_enum_variant_access(arena, semantic, &qualified, mir, block);
                        }
                    }
                }
                let (mut obj_op, blk) = self.lower_expression(arena, semantic, *object, mir, block);
                while let Some(_inner_ty) = self.get_reference_inner_type(&obj_op, mir) {
                    let deref_local = self.fresh_local(mir);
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
                    self.fresh_local(mir)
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
            Node::CallExpression { function, arguments, .. } => {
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
                            // Infer concrete types from call arguments
                            let concrete_types: Vec<ShahinType> = arguments.iter()
                                .filter_map(|arg_id| {
                                    let tid = semantic.type_of(*arg_id)?;
                                    Some(self.map_semantic_type(semantic, tid))
                                })
                                .collect();
                            let mangled = self.mangle_name(&fn_str, &concrete_types);
                            Operand::Constant(self.number_type(), Constant::String(mangled))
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
                // C1: Use semantic type for function call result
                let ret_type = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    ty
                } else {
                    // Fallback: try to resolve from function name
                    match arena.get(*function) {
                        Node::Identifier { name: fn_name, .. } => {
                            let fn_str = self.sym_str(*fn_name);
                            self.fn_return_types.get(&fn_str).copied().unwrap_or_else(|| self.number_type())
                        }
                        _ => self.number_type(),
                    }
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
                    if self.type_context.lookup_by_name(&enum_name).is_some() {
                        let method_str = self.sym_str(*method);
                        let qualified = format!("{}::{}", enum_name, method_str);
                        return self.lower_enum_constructor(arena, semantic, &qualified, arguments, mir, block);
                    }
                }
                // 1. Lower the receiver (object) expression
                let (receiver_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
 
                // 2. Determine the struct name from the object node for name mangling
                // Uses semantic_arena::TypeId directly — no identity recreation.
                let struct_name = semantic.type_of(*object)
                    .and_then(|sem_tid| self.extract_struct_name_from_type_id(semantic, sem_tid));
                // 3. Build the mangled function name: StructName#methodName
                let method_str = self.sym_str(*method);
                let raw_func_name = if let Some(ref sn) = struct_name {
                    format!("{}#{}", sn, method_str)
                } else {
                    method_str.clone()
                };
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
                        let counter_local = self.fresh_local(mir);
                        let counter_place = Place::Local { local: counter_local, projection: vec![] };
                        let b = mir.block_mut(cond_block);
                        b.push_instruction(Instruction::StorageLive(counter_local));
                        let (count_op, after_count) = self.lower_expression(arena, semantic, *count_id, mir, cond_block);
                        let b = mir.block_mut(after_count);
                        b.push_instruction(Instruction::Assign(counter_place.clone(), Rvalue::Use(self.number_type(), count_op)));
                        let one_local = self.fresh_local(mir);
                        let one_place = Place::Local { local: one_local, projection: vec![] };
                        let b = mir.block_mut(after_count);
                        b.push_instruction(Instruction::StorageLive(one_local));
                        b.push_instruction(Instruction::Assign(one_place.clone(), Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(1)))));
                        let zero_local = self.fresh_local(mir);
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
                        let sub_local = self.fresh_local(mir);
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
                let local_id = self.fresh_local(mir);
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::StorageLive(local_id));
                for (i, elem_id) in elements.iter().enumerate() {
                    let (op, blk) = self.lower_expression(arena, semantic, *elem_id, mir, cur);
                    cur = blk;
                    let field_place = Place::Local {
                        local: local_id,
                        projection: vec![Projection::Field(i as u32)],
                    };
                    let b = mir.block_mut(cur);
                    b.push_instruction(Instruction::Assign(field_place, Rvalue::Use(self.number_type(), op)));
                }
                (Operand::Copy(self.number_type(), place), cur)
            }
            Node::IndexExpression { left, index, .. } => {
                let (obj_op, blk) = self.lower_expression(arena, semantic, *left, mir, block);
                let (idx_op, cur) = self.lower_expression(arena, semantic, *index, mir, blk);
                let local_id = self.fresh_local(mir);
                let dest = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::Assign(
                    dest.clone(),
                    Rvalue::BinaryOp(self.number_type(), BinaryOp::Add, obj_op, idx_op),
                ));
                (Operand::Copy(self.number_type(), dest), cur)
            }
            Node::DereferenceExpression { target, .. } => {
                match arena.get(*target) {
                    Node::Identifier { name, .. } => {
                        if let Some(ptr_local) = self.lookup_var(*name) {
                            let local_id = self.fresh_local(mir);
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
                        let local_id = self.fresh_local(mir);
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
            Node::MapLiteral { pairs: _, .. } => {
                // Map literal: { key1: val1, key2: val2 }
                // We represent maps as an opaque reference type for now
                let local_id = self.fresh_local(mir);
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.push_instruction(Instruction::StorageLive(local_id));
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(0))), // placeholder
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
                    let deref_local = self.fresh_local(mir);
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
                let local_id = self.fresh_local(mir);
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
                    if let Some(struct_tid) = self.type_context.lookup_by_name(&struct_type_name) {
                        if let Some(fields) = self.type_context.get_struct_fields(struct_tid) {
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
        if let Some(type_id) = self.type_context.lookup_by_name(enum_name) {
            if let Some(ShahinType::Enum(_, variants)) = self.type_context.lookup(type_id).cloned() {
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

    fn convert_source_and_analyze(source: &str) -> (Arena<Node>, NodeId, InternPool, crate::semantic_arena::SemanticArena) {
        let (arena, root, pool) = convert_source(source);
        let mut semantic = crate::semantic_arena::SemanticArena::new();
        semantic.analyze(&arena, root, &pool);
        (arena, root, pool, semantic)
    }

    #[test]
    fn test_arena_to_mir_empty_function() {
        let source = "دالة foo() { }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].name.as_deref(), Some("foo"));
    }

    #[test]
    fn test_arena_to_mir_let_number() {
        let source = "دالة foo() { متغير س = 42; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].locals.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_binary_op() {
        let source = "دالة foo() { متغير س = 1 + 2; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_main_function() {
        let source = "دالة الرئيسية() { }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
        assert!(fns[0].is_entry);
    }

    #[test]
    fn test_arena_to_mir_while_loop() {
        let source = "دالة foo() { بينما (1) { } }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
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
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_array_literal() {
        let source = "دالة foo() { متغير س = [1, 2, 3]; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_call_no_args() {
        let source = "دالة foo() { } دالة bar() { foo(); }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 2);
    }

    #[test]
    fn test_arena_to_mir_nested_block() {
        let source = "دالة foo() { { متغير س = 1; } }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_const() {
        let source = "دالة foo() { ثابت س = 42; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_prefix_neg() {
        let source = "دالة foo() { متغير س = -5; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
    }

    #[test]
    fn test_arena_to_mir_reference() {
        let source = "دالة foo() { متغير س = 1; متغير ص = &س; }";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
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
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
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
        let (arena, root, pool, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
        // A2.3.6: Struct type exists in SemanticArena (canonical source)
        let struct_tid = semantic.lookup_type_id_by_name("نقطه", &pool);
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
        let (arena, root, pool, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        // A2.3.6: Struct type comes from SemanticArena
        let struct_tid = semantic.lookup_type_id_by_name("نقطه", &pool);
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
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty());
    }

    #[test]
    fn test_c1_metrics_baseline() {
        // This test provides a measurable baseline for C1 migration.
        // It runs several programs and reports typed vs fallback local counts.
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
        let mut total_fallback = 0usize;

        for (label, source) in &programs {
            let (arena, root, pool) = convert_source(source);
            let semantic = crate::semantic_arena::SemanticArena::new();
            let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
            assert!(errors.is_empty(), "{}: Errors: {:?}", label, errors);
            let fn_typed: usize = fns.iter().map(|f| f.typed_locals_count).sum();
            let fn_fallback: usize = fns.iter().map(|f| f.fallback_locals_count).sum();
            println!(
                "  {:<20} typed: {:>3}  fallback: {:>3}  total_locals: {:>3}",
                label, fn_typed, fn_fallback, fn_typed + fn_fallback
            );
            total_typed += fn_typed;
            total_fallback += fn_fallback;
        }
        println!("--- C1 Baseline ---");
        println!("  Total typed:    {}", total_typed);
        println!("  Total fallback: {}", total_fallback);
        println!("  Total locals:   {}", total_typed + total_fallback);
        println!("-------------------");
    }

}
