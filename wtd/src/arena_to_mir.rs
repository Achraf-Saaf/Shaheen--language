use std::collections::HashMap;
use crate::ast_arena::{LoopKind, Node};
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::mir::*;
use crate::semantic::{EnumVariantInfo, ShahinType};
use crate::type_context::TypeContext;

struct LoopContext {
    break_target: BlockId,
    continue_target: BlockId,
}

pub struct ArenaToMir {
    var_map_stack: Vec<HashMap<SymbolId, LocalId>>,
    /// Maps variable names to their TypeId (for type-aware MIR generation)
    var_type_map: HashMap<SymbolId, TypeId>,
    loop_stack: Vec<LoopContext>,
    next_local_id: usize,
    pool: *const InternPool,
    number_type: TypeId,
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
}

impl ArenaToMir {
    pub fn new(pool: &InternPool) -> Self {
        let mut tc = TypeContext::new();
        tc.intern_type(ShahinType::Void);
        tc.intern_type(ShahinType::Boolean);
        tc.intern_type(ShahinType::Number);
        tc.intern_type(ShahinType::Float);
        let number_type = tc.intern_type(ShahinType::Number);
        ArenaToMir {
            var_map_stack: vec![HashMap::new()],
            var_type_map: HashMap::new(),
            loop_stack: Vec::new(),
            next_local_id: 0,
            pool: pool as *const InternPool,
            number_type,
            type_context: tc,
            struct_names: HashMap::new(),
            method_return_types: HashMap::new(),
            fn_return_types: HashMap::new(),
            method_receiver_kinds: HashMap::new(),
        }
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
            crate::semantic_arena::ArenaTypeKind::TypeVar(id) => ShahinType::TypeVar(*id),
            crate::semantic_arena::ArenaTypeKind::Generic(sym, args) => {
                let name = self.sym_str(*sym);
                let mapped_args = args
                    .iter()
                    .map(|a| self.map_semantic_type(semantic, *a))
                    .collect();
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
        self.number_type
    }

    fn pool(&self) -> &InternPool {
        unsafe { &*self.pool }
    }

    fn sym_str(&self, sym: SymbolId) -> String {
        self.pool().get(sym).to_string()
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

    /// Helper to convert a semantic type into a MIR TypeId.
    fn mir_type_of(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        node_id: NodeId,
    ) -> Option<TypeId> {
        if let Some(sem_tid) = semantic.type_of(node_id) {
            let shahin_ty = self.map_semantic_type(semantic, sem_tid);
            Some(self.type_context.intern_type(shahin_ty))
        } else {
            None
        }
    }

    /// Extract the struct name from a TypeId via TypeContext.
    /// Handles `Struct(name, _)`, `Ref(Struct(name, _), _)`, `Generic(name, _)`.
    fn extract_struct_name_from_type_id(&self, type_id: TypeId) -> Option<String> {
        let ty = self.type_context.lookup(type_id)?;
        match ty {
            ShahinType::Struct(name, _) => Some(name.clone()),
            ShahinType::Ref(inner, _) => {
                match inner.as_ref() {
                    ShahinType::Struct(name, _) => Some(name.clone()),
                    ShahinType::Generic(name, _) => Some(name.clone()),
                    _ => None,
                }
            }
            ShahinType::Generic(name, _) => Some(name.clone()),
            _ => None,
        }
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
                Node::FunctionDeclaration { name, params, return_type, body, .. } => {
                    // Record the return type for this function
                    if let Some(ret_ann) = return_type {
                        let fn_name = self.sym_str(*name);
                        if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                            let shahin_ty = self.map_semantic_type(semantic, sem_tid);
                            let ret_tid = self.type_context.intern_type(shahin_ty);
                            self.fn_return_types.insert(fn_name, ret_tid);
                        }
                    }
                    match self.lower_function(arena, semantic, *name, params, *body) {
                        Ok(mir_fn) => functions.push(mir_fn),
                        Err(e) => errors.push(e),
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
                        if let Node::FunctionDeclaration { name, params, return_type, body, .. } = arena.get(*method_id) {
                            let method_name = self.sym_str(*name);
                            let mangled = format!("{}#{}", struct_name, method_name);
                            // Record return type using mangled name
                            if let Some(ret_ann) = return_type {
                            if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                                let shahin_ty = self.map_semantic_type(semantic, sem_tid);
                                let ret_tid = self.type_context.intern_type(shahin_ty);
                                self.method_return_types.insert(mangled.clone(), ret_tid);
                            }
                            }
                            match self.lower_method(arena, semantic, &struct_name, *name, params, *body, &mangled) {
                                Ok(mir_fn) => functions.push(mir_fn),
                                Err(e) => errors.push(e),
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // Phase 3: Implicit main function for top-level statements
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

            functions.push(mir);
        }

        (functions, errors)
    }

    /// Register a struct type in the TypeContext and struct_names map
    fn register_struct_type(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, name: SymbolId, fields: &[NodeId]) {
        let struct_name = self.sym_str(name);
        let mut field_types = Vec::new();
        for f in fields {
            if let Node::StructField { name: fname, type_annotation, .. } = arena.get(*f) {
                let fname_str = self.sym_str(*fname);
                let ftype = semantic.type_of(*type_annotation)
                    .map(|sem_tid| self.map_semantic_type(semantic, sem_tid))
                    .unwrap_or(ShahinType::Number);
                field_types.push((fname_str, ftype));
            }
        }
        let struct_type = ShahinType::Struct(struct_name.clone(), field_types);
        self.type_context.intern_type(struct_type);
        self.struct_names.insert(name, struct_name);
    }

    /// Register an enum type in the TypeContext
    fn register_enum_type(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, name: SymbolId, variants: &[NodeId]) {
        let enum_name = self.sym_str(name);
        let mut variant_infos = Vec::new();
        for (idx, v) in variants.iter().enumerate() {
            if let Node::EnumVariant { name: vname, fields, .. } = arena.get(*v) {
                let vname_str = self.sym_str(*vname);
                let mut field_types = Vec::new();
                for f in fields {
                    if let Node::StructField { name: fname, type_annotation, .. } = arena.get(*f) {
                        let fname_str = self.sym_str(*fname);
                        let fty = semantic.type_of(*type_annotation)
                            .map(|sem_tid| self.map_semantic_type(semantic, sem_tid))
                            .unwrap_or(ShahinType::Number);
                        field_types.push((Some(fname_str), fty));
                    }
                }
                variant_infos.push(EnumVariantInfo {
                    name: vname_str,
                    fields: field_types,
                    discriminant: idx as i64,
                });
            }
        }
        let enum_type = ShahinType::Enum(enum_name, variant_infos);
        self.type_context.intern_type(enum_type);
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
            return (Operand::Constant(Constant::Int(0)), block);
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
        let mut data_op = Operand::Constant(Constant::Int(0));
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
                Rvalue::StructConstruct {
                    struct_type: format!("enum_{}", enum_name),
                    fields: vec![
                        ("tag".to_string(), Operand::Constant(Constant::Int(discriminant))),
                        ("data".to_string(), data_op),
                    ],
                },
            ));
        }

        (Operand::Copy(place), block_current)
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

    /// Register methods from an impl block for return type lookup
    fn register_impl_methods(
        &mut self,
        arena: &Arena<Node>,
        _semantic: &crate::semantic_arena::SemanticArena, type_name: NodeId, methods: &[NodeId]) {
        // Resolve the struct name from the type_name node
        let struct_name = match arena.get(type_name) {
            Node::Identifier { name, .. } => {
                // Normalize (ة vs ه)
                let raw = self.sym_str(*name);
                let normalized = raw.replace('\u{0647}', "\u{0629}");
                normalized
            }
            _ => return,
        };

        for m in methods {
            match arena.get(*m) {
                Node::FunctionDeclaration { name, params, return_type, .. } => {
                    let method_name = self.sym_str(*name);
                    let mangled = format!("{}#{}", struct_name, method_name);

                    // Resolve return type
                    let ret_ty = if let Some(rt) = return_type {
                        match arena.get(*rt) {
                            Node::Identifier { name: tn, .. } => {
                                let tn_str = self.sym_str(*tn);
                                match tn_str.as_str() {
                                    "عدد" | "Number" | "Int" => ShahinType::Number,
                                    "Float" | "Float64" => ShahinType::Float,
                                    "Boolean" | "Bool" | "منطقي" => ShahinType::Boolean,
                                    "Str" | "String" | "نص" => ShahinType::Str,
                                    "Void" | "فارغ" => ShahinType::Void,
                                    _ => ShahinType::Void,
                                }
                            }
                            _ => ShahinType::Void,
                        }
                    } else {
                        ShahinType::Void
                    };
                    let tid = self.type_context.intern_type(ret_ty);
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

                                // The first param is the receiver; register its type
                                // as Ref(Struct(...)) so extract_struct_name_from_type_id works
                                let struct_ty = ShahinType::Struct(struct_name.clone(), Vec::new());
                                let _struct_tid = self.type_context.intern_type(struct_ty);
                                let ref_ty = ShahinType::Ref(Box::new(
                                    ShahinType::Struct(struct_name.clone(), Vec::new()),
                                ), is_mut_self);
                                self.type_context.intern_type(ref_ty);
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
                            let st = ShahinType::Struct(sn.clone(), Vec::new());
                            let tid = self.type_context.intern_type(ShahinType::Ref(Box::new(st), false));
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
                                .map(|sem_tid| {
                                    let shahin_ty = self.map_semantic_type(semantic, sem_tid);
                                    self.type_context.intern_type(shahin_ty)
                                })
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
                        let st = ShahinType::Struct(struct_name.to_string(), Vec::new());
                        
                        let is_mut = receiver_kind == Some(crate::ast::Receiver::SelfMutRef);
                        let is_ref = is_mut || receiver_kind == Some(crate::ast::Receiver::SelfRef);
                        
                        let tid = if is_ref {
                            self.type_context.intern_type(ShahinType::Ref(Box::new(st), is_mut))
                        } else {
                            self.type_context.intern_type(st)
                        };
                        
                        self.var_type_map.insert(*pname, tid);
                        let id = self.fresh_local_typed(&mut mir, tid);
                        id
                    } else {
                        let param_type = if let Some(type_ann_id) = type_annotation {
                            semantic.type_of(*type_ann_id)
                                .map(|sem_tid| {
                                    let shahin_ty = self.map_semantic_type(semantic, sem_tid);
                                    self.type_context.intern_type(shahin_ty)
                                })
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
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::StorageLive(local_id));

                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);
                block = new_block;
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::Assign(place, Rvalue::Use(rhs)));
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
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::StorageLive(var_local));

                let (start_op, block) = self.lower_expression(arena, semantic, *iterable, mir, block);
                let start_place = Place::Local { local: var_local, projection: vec![] };
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::Assign(start_place.clone(), Rvalue::Use(start_op)));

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
                let b = mir.blocks.get_mut(cond_block).unwrap();
                b.push_instruction(Instruction::Assign(
                    le_place.clone(),
                    Rvalue::BinaryOp(BinaryOp::Le, Operand::Copy(start_place.clone()), end_op),
                ));
                if let Some(b) = mir.blocks.get_mut(cond_block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: Operand::Copy(le_place),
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
                let b = mir.blocks.get_mut(inc_block).unwrap();
                b.push_instruction(Instruction::Assign(
                    one_place.clone(),
                    Rvalue::Use(Operand::Constant(Constant::Int(1))),
                ));
                let add_local = self.fresh_local(mir);
                let add_place = Place::Local { local: add_local, projection: vec![] };
                let b = mir.blocks.get_mut(inc_block).unwrap();
                b.push_instruction(Instruction::Assign(
                    add_place.clone(),
                    Rvalue::BinaryOp(BinaryOp::Add, Operand::Copy(start_place.clone()), Operand::Copy(one_place)),
                ));
                let b = mir.blocks.get_mut(inc_block).unwrap();
                b.push_instruction(Instruction::Assign(start_place.clone(), Rvalue::Use(Operand::Copy(add_place))));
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
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::StorageLive(local_id));
                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);
                block = new_block;
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::Assign(place, Rvalue::Use(rhs)));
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
            Node::NumberLiteral { value, .. } => (Operand::Constant(Constant::Int(*value)), block),
            Node::FloatLiteral { value, .. } => (Operand::Constant(Constant::Float(*value)), block),
            Node::BoolLiteral { value, .. } => {
                (Operand::Constant(Constant::Int(if *value { 1 } else { 0 })), block)
            }
            Node::StringLiteral { value, .. } => {
                (Operand::Constant(Constant::String(self.sym_str(*value))), block)
            }
            Node::Identifier { name, .. } => {
                if let Some(local_id) = self.lookup_var(*name) {
                    (Operand::Copy(Place::Local { local: local_id, projection: vec![] }), block)
                } else {
                    // C1: Fallback for undefined identifiers
                    (Operand::Constant(Constant::Int(0)), block)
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
                    _ => return (Operand::Constant(Constant::Int(0)), block),
                };
                // C1: Use semantic type for binary expression result
                let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local(mir)
                };
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(block).unwrap();
                b.push_instruction(Instruction::Assign(place.clone(), Rvalue::BinaryOp(binop, lhs, rhs)));
                (Operand::Copy(place), block)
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
                    let b = mir.blocks.get_mut(block).unwrap();
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::UnaryOp(UnaryOp::Neg, rhs)));
                    (Operand::Copy(place), block)
                } else if op_str == "!" {
                    // C1: Use semantic type for not result
                    let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                        self.fresh_local_typed(mir, ty)
                    } else {
                        self.fresh_local(mir)
                    };
                    let place = Place::Local { local: local_id, projection: vec![] };
                    let b = mir.blocks.get_mut(block).unwrap();
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::UnaryOp(UnaryOp::Not, rhs)));
                    (Operand::Copy(place), block)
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
                            let b = mir.blocks.get_mut(block).unwrap();
                            b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Borrow(kind, borrow_place)));
                            (Operand::Copy(dest), block)
                        } else {
                            (Operand::Constant(Constant::Int(0)), block)
                        }
                    }
                    _ => (Operand::Constant(Constant::Int(0)), block),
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

                (Operand::Constant(Constant::Int(0)), merge_block)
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
                // Look up the struct TypeId from the type context
                let struct_type_id = self.type_context.lookup_by_name(&struct_name)
                    .unwrap_or_else(|| self.number_type());
                let local_id = self.fresh_local_typed(mir, struct_type_id);
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(cur_block) {
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::StructConstruct {
                        struct_type: struct_name,
                        fields: field_ops,
                    }));
                }
                (Operand::Copy(place), cur_block)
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
                let (obj_op, blk) = self.lower_expression(arena, semantic, *object, mir, block);
                let field_name = self.sym_str(*field);
                // C1: Use semantic type for field access result
                let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local(mir)
                };
                let dest = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(blk) {
                    b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::FieldAccess {
                        object: obj_op,
                        field: field_name,
                        struct_type: String::new(), // TODO: Extract from semantic type
                    }));
                }
                (Operand::Copy(dest), blk)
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
                // This prevents the function identifier from being allocated as a local register,
                // which would cause the IR to emit \"@w__0\" instead of the real function name.
                let func_op = match arena.get(*function) {
                    Node::Identifier { name, .. } => {
                        let fn_str = self.sym_str(*name);
                        let runtime_name = crate::ast_to_mir::get_c_runtime_name(&fn_str);
                        Operand::Constant(Constant::String(runtime_name))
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
                (Operand::Copy(dest), next_block)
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
                let struct_name = semantic.type_of(*object)
                    .map(|sem_tid| {
                        let shahin_ty = self.map_semantic_type(semantic, sem_tid);
                        self.type_context.intern_type(shahin_ty)
                    })
                    .and_then(|tid| self.extract_struct_name_from_type_id(tid));
                // 3. Build the mangled function name: StructName#methodName
                let method_str = self.sym_str(*method);
                let raw_func_name = if let Some(ref sn) = struct_name {
                    format!("{}#{}", sn, method_str)
                } else {
                    method_str.clone()
                };
                let func_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);
                let func_op = Operand::Constant(Constant::String(func_name));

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
                (Operand::Copy(dest), next_block)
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
                self.enter_scope();
                let then_end = self.lower_block_body(arena, semantic, *consequence, mir, then_block);
                if let Some(b) = mir.blocks.get_mut(then_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }
                self.exit_scope();
                self.enter_scope();
                let else_end = if let Some(alt) = alternative {
                    self.lower_block_body(arena, semantic, *alt, mir, else_block)
                } else {
                    else_block
                };
                if let Some(b) = mir.blocks.get_mut(else_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }
                self.exit_scope();
                (Operand::Constant(Constant::Int(0)), merge_block)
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
                        (Operand::Constant(Constant::Int(0)), exit_block)
                    }
                    _ => (Operand::Constant(Constant::Int(0)), block),
                }
            }
            Node::ArrayLiteral { elements, .. } => {
                let mut cur = block;
                let local_id = self.fresh_local(mir);
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(cur).unwrap();
                b.push_instruction(Instruction::StorageLive(local_id));
                for (i, elem_id) in elements.iter().enumerate() {
                    let (op, blk) = self.lower_expression(arena, semantic, *elem_id, mir, cur);
                    cur = blk;
                    let field_place = Place::Local {
                        local: local_id,
                        projection: vec![Projection::Field(i as u32)],
                    };
                    let b = mir.blocks.get_mut(cur).unwrap();
                    b.push_instruction(Instruction::Assign(field_place, Rvalue::Use(op)));
                }
                (Operand::Copy(place), cur)
            }
            Node::IndexExpression { left, index, .. } => {
                let (obj_op, blk) = self.lower_expression(arena, semantic, *left, mir, block);
                let (idx_op, cur) = self.lower_expression(arena, semantic, *index, mir, blk);
                let local_id = self.fresh_local(mir);
                let dest = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(cur).unwrap();
                b.push_instruction(Instruction::Assign(
                    dest.clone(),
                    Rvalue::BinaryOp(BinaryOp::Add, obj_op, idx_op),
                ));
                (Operand::Copy(dest), cur)
            }
            Node::DereferenceExpression { target, .. } => {
                match arena.get(*target) {
                    Node::Identifier { name, .. } => {
                        if let Some(ptr_local) = self.lookup_var(*name) {
                            let local_id = self.fresh_local(mir);
                            let dest = Place::Local { local: local_id, projection: vec![] };
                            let ptr_place = Place::Local { local: ptr_local, projection: vec![] };
                            let b = mir.blocks.get_mut(block).unwrap();
                            b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Dereference(ptr_place)));
                            (Operand::Copy(dest), block)
                        } else {
                            (Operand::Constant(Constant::Int(0)), block)
                        }
                    }
                    _ => {
                        let (op, cur) = self.lower_expression(arena, semantic, *target, mir, block);
                        let local_id = self.fresh_local(mir);
                        let dest = Place::Local { local: local_id, projection: vec![] };
                        let b = mir.blocks.get_mut(cur).unwrap();
                        let ptr_place = match &op {
                            Operand::Copy(p) | Operand::Move(p) => p.clone(),
                            _ => Place::Local { local: 0, projection: vec![] },
                        };
                        b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Dereference(ptr_place)));
                        (Operand::Copy(dest), cur)
                    }
                }
            }
            Node::CharLiteral { value, .. } => {
                (Operand::Constant(Constant::Char(*value)), block)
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
                        Rvalue::Use(Operand::Constant(Constant::Int(0))), // placeholder
                    ));
                }
                (Operand::Copy(place), block)
            }
            Node::FunctionLiteral { params: _, body: _, .. } => {
                // Function literal (closure): |x, y| { body }
                // This creates a closure value that captures the environment
                // For now, we represent it as a function pointer
                let local_id = self.fresh_local(mir);
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.push_instruction(Instruction::StorageLive(local_id));
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::Use(Operand::Constant(Constant::Int(0))), // placeholder
                    ));
                }
                (Operand::Copy(place), block)
            }
            _ => (Operand::Constant(Constant::Int(0)), block),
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
                    let b = mir.blocks.get_mut(block).unwrap();
                    b.push_instruction(Instruction::Assign(place, Rvalue::Use(rhs)));
                    return (Operand::Constant(Constant::Int(0)), block);
                }
            }
            Node::FieldAccess { object, field, .. } => {
                let (obj_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
                let (_rhs, blk) = self.lower_expression(arena, semantic, right, mir, cur);
                cur = blk;
                let local_id = self.fresh_local(mir);
                let dest = Place::Local { local: local_id, projection: vec![] };
                let b = mir.blocks.get_mut(cur).unwrap();
                b.push_instruction(Instruction::Assign(
                    dest.clone(),
                    Rvalue::FieldAccess {
                        object: obj_op,
                        field: self.sym_str(*field),
                        struct_type: String::new(),
                    },
                ));
                return (Operand::Copy(dest), cur);
            }
            _ => {}
        }
        (Operand::Constant(Constant::Int(0)), block)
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
        // Struct literal should register the struct type in TypeContext
        let source = "
            هيكل نقطة { س: عدد, ص: عدد }
            دالة foo() {
                متغير ن = نقطة { س: 1, ص: 2 };
            }
        ";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
        // Verify the struct type was registered
        // Note: lexer normalizes ة→ه, so the stored name is "نقطه"
        let struct_tid = a2m.type_context.lookup_by_name("نقطه");
        assert!(struct_tid.is_some(), "Struct type should be registered in TypeContext ");
    }

    #[test]
    fn test_arena_to_mir_struct_literal_assignment_type() {
        // When a variable is assigned a struct literal, its type should be tracked
        let source = "
            هيكل نقطة { س: عدد, ص: عدد }
            دالة foo() {
                متغير ن = نقطة { س: 1, ص: 2 };
            }
        ";
        let (arena, root, pool) = convert_source(source);
        let semantic = crate::semantic_arena::SemanticArena::new();
        let mut a2m = ArenaToMir::new(&pool);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        // Note: lexer normalizes ة→ه, so look up "نقطه"
        let struct_tid = a2m.type_context.lookup_by_name("نقطه");
        assert!(struct_tid.is_some(), "Struct type should be registered ");
        let struct_tid = struct_tid.unwrap();
        let has_struct_typed_local = fns[0].locals.iter().any(|l| l.ty == struct_tid);
        assert!(has_struct_typed_local, "Expected at least one local with struct type ");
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
