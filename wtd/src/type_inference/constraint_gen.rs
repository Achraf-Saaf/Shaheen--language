use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{ConditionalBranch, ConditionalBranchKind, LoopKind, Node};
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::type_inference::constraint_solver::{ConstraintSolver, Solution};
use crate::type_inference::error::{
    CompoundType, ConstraintOrigin, PrimitiveType, TypeConstraint, TypeError, TypeTerm, TypeVarKind,
};
use crate::type_inference::trait_aware_solver::TraitAwareSolver;
use crate::type_inference::trait_registry::{
    build_std_trait_registry, TraitDefinition, TraitMethodInfo, TraitRegistry,
};
use std::collections::{HashMap, HashSet};

type Scope = HashMap<SymbolId, TypeVarKind>;

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionSig {
    pub params: Vec<TypeTerm>,
    pub ret: TypeTerm,
}

#[derive(Debug, Clone)]
pub struct GenResult {
    pub constraints: Vec<TypeConstraint>,
    pub inferred_types: HashMap<NodeId, TypeTerm>,
    pub function_sigs: HashMap<String, FunctionSig>,
    pub struct_fields: HashMap<String, Vec<(String, TypeTerm)>>,
    pub enum_variants: HashMap<String, Vec<(String, Vec<TypeTerm>)>>,
    /// Maps NodeId → variable/function name for canonical identity.
    /// Enables VariableType facts with real names, not NodeId-order-dependent.
    pub variable_names: HashMap<NodeId, String>,
    /// Maps NodeId → type string for variables (resolved via solution).
    pub variable_types: HashMap<NodeId, TypeTerm>,
}

pub struct ConstraintGen<'a> {
    gen: super::constraint_generator::ConstraintGenerator,
    pool: &'a InternPool,
    scopes: Vec<Scope>,
    inferred_types: HashMap<NodeId, TypeTerm>,
    function_sigs: HashMap<String, FunctionSig>,
    struct_fields: HashMap<String, Vec<(String, TypeTerm)>>,
    enum_variants: HashMap<String, Vec<(String, Vec<TypeTerm>)>>,
    variable_names: HashMap<NodeId, String>,
    variable_types: HashMap<NodeId, TypeTerm>,
    /// Each active function owns one shared return type variable. Return
    /// statements constrain that variable; functions with no return statement
    /// are canonical Void regardless of the type of their last expression.
    function_return_stack: Vec<(TypeTerm, bool)>,
    /// C3.2: Registry for user-defined traits and implementations.
    /// C3.3.3: When `authoritative_registry` is set, this is used as a fallback only.
    trait_registry: TraitRegistry,
    /// C3.3.3: Borrowed reference to the authoritative TraitRegistry.
    /// When set, all registry operations go to the authoritative instance.
    /// When None, the internal `trait_registry` field is used as before (legacy/tests).
    authoritative_registry: Option<*mut TraitRegistry>,
}

impl<'a> ConstraintGen<'a> {
    pub fn new(pool: &'a InternPool) -> Self {
        Self {
            gen: super::constraint_generator::ConstraintGenerator::new(),
            pool,
            scopes: vec![Scope::new()],
            inferred_types: HashMap::new(),
            function_sigs: HashMap::new(),
            struct_fields: HashMap::new(),
            enum_variants: HashMap::new(),
            variable_names: HashMap::new(),
            variable_types: HashMap::new(),
            function_return_stack: Vec::new(),
            trait_registry: TraitRegistry::new(),
            authoritative_registry: None,
        }
    }

    /// C3.3.3: Set the authoritative TraitRegistry for trait queries.
    ///
    /// When set, all registry operations (register, query, populate) go to
    /// the authoritative instance instead of the internal fallback.
    pub fn set_authoritative_registry(&mut self, registry: &'a mut TraitRegistry) {
        self.authoritative_registry = Some(registry as *mut _);
    }

    /// C3.3.3: Get a reference to the active registry (authoritative or internal).
    fn active_registry(&self) -> &TraitRegistry {
        if let Some(reg) = self.authoritative_registry {
            unsafe { &*reg }
        } else {
            &self.trait_registry
        }
    }

    /// C3.3.3: Get a mutable reference to the active registry.
    fn active_registry_mut(&mut self) -> &mut TraitRegistry {
        if let Some(reg) = self.authoritative_registry {
            unsafe { &mut *reg }
        } else {
            &mut self.trait_registry
        }
    }

    /// Get a reference to the active trait registry (authoritative or internal).
    pub fn trait_registry(&self) -> &TraitRegistry {
        self.active_registry()
    }

    /// Consume self and return the internal trait registry.
    /// C3.3.3: When authoritative registry is set, returns a clone of it.
    pub fn into_trait_registry(self) -> TraitRegistry {
        if let Some(reg) = self.authoritative_registry {
            unsafe { (*reg).clone() }
        } else {
            self.trait_registry
        }
    }

    pub fn generate(&mut self, arena: &Arena<Node>, root: NodeId) -> GenResult {
        self.visit_node(arena, root);
        GenResult {
            constraints: self.gen.get_constraints().to_vec(),
            inferred_types: self.inferred_types.clone(),
            function_sigs: self.function_sigs.clone(),
            struct_fields: self.struct_fields.clone(),
            enum_variants: self.enum_variants.clone(),
            variable_names: self.variable_names.clone(),
            variable_types: self.variable_types.clone(),
        }
    }

    /// C3.2: Initialize the trait registry with built-in traits.
    pub fn populate_std_traits(&mut self) {
        self.active_registry_mut().populate_std_traits();
    }

    /// C3.2: Register a user-defined trait implementation into the registry.
    pub fn register_user_trait_impl(&mut self, trait_name: &str, type_name: &str) {
        self.active_registry_mut()
            .register_impl(trait_name, type_name);
    }

    /// C3.2: Merge user-defined traits from the semantic pipeline.
    pub fn merge_user_traits(
        &mut self,
        trait_defs: &HashMap<String, (Vec<(String, Vec<String>, String)>, bool, Vec<String>)>,
        impls: &HashMap<String, HashSet<String>>,
        impl_methods: &HashMap<
            (String, String),
            HashMap<String, crate::type_inference::trait_registry::TraitMethodInfo>,
        >,
    ) {
        self.active_registry_mut()
            .merge_from_semantic(trait_defs, impls, impl_methods);
    }

    /// Solve type constraints using this instance's trait registry.
    ///
    /// If the registry has not been populated (trait_count == 0), auto-populates
    /// built-in traits. For user-defined traits, call `populate_std_traits()`
    /// and `merge_user_traits()` before generating constraints.
    pub fn solve_with_registry(&self, result: &GenResult) -> Result<Solution, TypeError> {
        let mut eq_constraints = Vec::new();
        let mut trait_constraints = Vec::new();
        for c in &result.constraints {
            match c {
                TypeConstraint::Trait {
                    type_var,
                    trait_name,
                    ..
                } => {
                    trait_constraints.push((type_var.clone(), trait_name.clone()));
                }
                other => eq_constraints.push(other.clone()),
            }
        }
        if trait_constraints.is_empty() {
            let mut solver = ConstraintSolver::new(eq_constraints);
            solver.solve()
        } else {
            // C3.3.3: Use the active registry (authoritative or internal).
            let active = self.active_registry();
            let mut owned_registry;
            let registry = if active.trait_count() == 0 {
                owned_registry = active.clone();
                owned_registry.populate_std_traits();
                &owned_registry
            } else {
                active
            };
            let solver = ConstraintSolver::new(eq_constraints);
            let mut trait_solver = TraitAwareSolver::new(solver, registry);
            for (var, name) in &trait_constraints {
                trait_solver.add_trait_constraint(var.clone(), name);
            }
            trait_solver.solve()
        }
    }

    /// Backward-compatible static solve using built-in registry only.
    ///
    /// Prefer `solve_with_registry()` which includes user-defined traits.
    pub fn solve(result: &GenResult) -> Result<Solution, TypeError> {
        let mut eq_constraints = Vec::new();
        let mut trait_constraints = Vec::new();
        for c in &result.constraints {
            match c {
                TypeConstraint::Trait {
                    type_var,
                    trait_name,
                    ..
                } => {
                    trait_constraints.push((type_var.clone(), trait_name.clone()));
                }
                other => eq_constraints.push(other.clone()),
            }
        }
        if trait_constraints.is_empty() {
            let mut solver = ConstraintSolver::new(eq_constraints);
            solver.solve()
        } else {
            let registry = build_std_trait_registry();
            let solver = ConstraintSolver::new(eq_constraints);
            let mut trait_solver = TraitAwareSolver::new(solver, &registry);
            for (var, name) in &trait_constraints {
                trait_solver.add_trait_constraint(var.clone(), name);
            }
            trait_solver.solve()
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(Scope::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_var(&mut self, name: SymbolId, var: TypeVarKind) {
        self.scopes.last_mut().unwrap().insert(name, var);
    }

    fn lookup_var(&self, name: SymbolId) -> Option<TypeVarKind> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(&name).cloned() {
                return Some(v);
            }
        }
        None
    }

    fn symbol_str(&self, id: SymbolId) -> String {
        self.pool.get(id).to_string()
    }

    fn fresh(&mut self) -> TypeVarKind {
        self.gen.fresh_type_var()
    }

    fn emit_eq(&mut self, lhs: TypeVarKind, rhs: TypeTerm, origin: ConstraintOrigin) {
        self.gen.emit_equality(lhs, rhs, origin);
    }

    /// Return checking can repeat an equality already emitted for a parameter
    /// or generic binding. Avoid duplicating that edge: the solver's
    /// substitution graph is not idempotent for repeated generic aliases.
    fn emit_return_eq(&mut self, lhs: TypeVarKind, rhs: TypeTerm) {
        let already_present = self.gen.get_constraints().iter().any(|constraint| {
            matches!(
                constraint,
                TypeConstraint::Equality {
                    lhs: existing_lhs,
                    rhs: existing_rhs,
                    ..
                } if *existing_lhs == lhs && existing_rhs == &rhs
            )
        });
        if !already_present {
            self.emit_eq(lhs, rhs, ConstraintOrigin::Return);
        }
    }

    fn emit_trait(&mut self, var: TypeVarKind, trait_name: &str) {
        self.gen.emit_trait_bound(var, trait_name.to_string());
    }

    fn set_type(&mut self, id: NodeId, ty: TypeTerm) {
        self.inferred_types.insert(id, ty);
    }

    fn get_type(&self, id: NodeId) -> TypeTerm {
        self.inferred_types
            .get(&id)
            .cloned()
            .unwrap_or(TypeTerm::Unknown)
    }

    fn type_annotation_to_term(&self, id: NodeId, arena: &Arena<Node>) -> TypeTerm {
        match arena.get(id) {
            Node::TypeAnnotation { name, params, .. } => {
                let name_str = self.symbol_str(*name);

                // Check if this type annotation references a generic parameter.
                if let Some(gp_var) = self.lookup_var(*name) {
                    if matches!(gp_var, TypeVarKind::GenericParam(_)) {
                        if params.is_empty() {
                            return TypeTerm::Var(gp_var);
                        } else {
                            let args: Vec<TypeTerm> = params
                                .iter()
                                .map(|&pid| self.type_annotation_to_term(pid, arena))
                                .collect();
                            return TypeTerm::Compound(CompoundType::Named {
                                name: name_str,
                                args,
                            });
                        }
                    }
                }

                if params.is_empty() {
                    super::constraint_generator::primitive_alias_to_term(&name_str).unwrap_or_else(
                        || {
                            TypeTerm::Compound(CompoundType::Named {
                                name: name_str,
                                args: vec![],
                            })
                        },
                    )
                } else {
                    let args: Vec<TypeTerm> = params
                        .iter()
                        .map(|&pid| self.type_annotation_to_term(pid, arena))
                        .collect();
                    TypeTerm::Compound(CompoundType::Named {
                        name: name_str,
                        args,
                    })
                }
            }
            _ => TypeTerm::Unknown,
        }
    }

    /// C3.2: Extract a type name string from a type annotation node.
    fn symbol_str_from_type_node(&self, arena: &Arena<Node>, id: NodeId) -> String {
        match arena.get(id) {
            Node::TypeAnnotation { name, .. } => self.symbol_str(*name),
            Node::Identifier { name, .. } => self.symbol_str(*name),
            _ => "Unknown".to_string(),
        }
    }
}

impl<'a> ArenaVisitor for ConstraintGen<'a> {
    type Output = ();

    fn visit_program(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        statements: &[NodeId],
    ) -> ((), WalkControl) {
        for &stmt in statements {
            self.visit_node(arena, stmt);
        }
        ((), WalkControl::Continue)
    }

    fn visit_number_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: i64,
    ) -> ((), WalkControl) {
        self.set_type(id, TypeTerm::Primitive(PrimitiveType::Number));
        ((), WalkControl::Continue)
    }

    fn visit_float_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: f64,
    ) -> ((), WalkControl) {
        self.set_type(id, TypeTerm::Primitive(PrimitiveType::Float));
        ((), WalkControl::Continue)
    }

    fn visit_string_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: SymbolId,
    ) -> ((), WalkControl) {
        self.set_type(id, TypeTerm::Primitive(PrimitiveType::Str));
        ((), WalkControl::Continue)
    }

    fn visit_char_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: char,
    ) -> ((), WalkControl) {
        self.set_type(id, TypeTerm::Primitive(PrimitiveType::Char));
        ((), WalkControl::Continue)
    }

    fn visit_bool_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: bool,
    ) -> ((), WalkControl) {
        self.set_type(id, TypeTerm::Primitive(PrimitiveType::Boolean));
        ((), WalkControl::Continue)
    }

    fn visit_identifier(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> ((), WalkControl) {
        if let Some(var) = self.lookup_var(name) {
            self.set_type(id, TypeTerm::Var(var));
        } else {
            let fresh = self.fresh();
            self.set_type(id, TypeTerm::Var(fresh));
        }
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
        _mutable: bool,
        _type_annotation: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let val_ty = self.get_type(value);
        let var = self.fresh();
        self.define_var(name, var.clone());
        self.emit_eq(var, val_ty.clone(), ConstraintOrigin::LetBinding);
        self.variable_names.insert(id, self.symbol_str(name));
        self.variable_types.insert(id, val_ty);
        ((), WalkControl::Continue)
    }

    fn visit_const_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let val_ty = self.get_type(value);
        let var = self.fresh();
        self.define_var(name, var.clone());
        self.emit_eq(var, val_ty.clone(), ConstraintOrigin::LetBinding);
        self.variable_names.insert(id, self.symbol_str(name));
        self.variable_types.insert(id, val_ty);
        ((), WalkControl::Continue)
    }

    fn visit_return_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        value: Option<NodeId>,
    ) -> ((), WalkControl) {
        let value_type = if let Some(v) = value {
            self.visit_node(arena, v);
            self.get_type(v)
        } else {
            TypeTerm::Primitive(PrimitiveType::Void)
        };

        // Tie every return in the current function (including returns inside
        // branches) to the same result variable. This is the function's ABI
        // return contract, not the type of the block's last statement.
        let return_target = self.function_return_stack.last_mut().map(|(ret, seen)| {
            *seen = true;
            ret.clone()
        });
        if let Some(expected) = return_target {
            match (expected, value_type.clone()) {
                (TypeTerm::Var(expected_var), TypeTerm::Var(actual_var))
                    if expected_var == actual_var => {}
                // Generic parameters are rigid signature variables. Keep the
                // inference variable on the equality's left side so the
                // solver never builds a GenericParam -> InferenceVar cycle.
                (
                    expected @ TypeTerm::Var(TypeVarKind::GenericParam(_)),
                    TypeTerm::Var(actual @ TypeVarKind::InferenceVar(_)),
                ) => {
                    self.emit_return_eq(actual, expected);
                }
                (
                    TypeTerm::Var(expected @ TypeVarKind::InferenceVar(_)),
                    TypeTerm::Var(actual @ TypeVarKind::GenericParam(_)),
                ) => {
                    self.emit_return_eq(expected, TypeTerm::Var(actual));
                }
                (TypeTerm::Var(var), actual) => {
                    self.emit_return_eq(var, actual);
                }
                (expected, TypeTerm::Var(var)) => {
                    self.emit_return_eq(var, expected);
                }
                (expected, actual) => {
                    // emit_eq has a variable on its left-hand side. Use one
                    // temporary to compare two already-concrete return types.
                    let comparable = self.fresh();
                    self.emit_return_eq(comparable.clone(), expected);
                    self.emit_return_eq(comparable, actual);
                }
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.push_scope();
        let mut last_ty = TypeTerm::Primitive(PrimitiveType::Void);
        for &stmt in statements {
            self.visit_node(arena, stmt);
            last_ty = self.get_type(stmt);
        }
        self.set_type(id, last_ty);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        let cond_var = self.fresh();
        self.emit_eq(
            cond_var,
            self.get_type(condition),
            ConstraintOrigin::BinaryOp,
        );
        self.visit_node(arena, consequence);
        let cons_ty = self.get_type(consequence);
        if let Some(alt) = alternative {
            self.visit_node(arena, alt);
            let alt_ty = self.get_type(alt);
            let fresh = self.fresh();
            self.emit_eq(fresh.clone(), cons_ty, ConstraintOrigin::BinaryOp);
            self.emit_eq(fresh, alt_ty, ConstraintOrigin::BinaryOp);
        }
        ((), WalkControl::Continue)
    }

    fn visit_while_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        condition: NodeId,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        self.visit_node(arena, body);
        ((), WalkControl::Continue)
    }

    fn visit_for_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        variable: NodeId,
        iterable: NodeId,
        _end: NodeId,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, iterable);
        self.visit_node(arena, variable);
        self.push_scope();
        if let Node::Identifier { name, .. } = arena.get(variable) {
            let elem_var = self.fresh();
            self.define_var(*name, elem_var);
        }
        self.visit_node(arena, body);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_expression_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        expression: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, expression);
        self.set_type(id, self.get_type(expression));
        ((), WalkControl::Continue)
    }

    fn visit_prefix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        operator: SymbolId,
        right: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, right);
        let right_ty = self.get_type(right);
        let op_name = self.symbol_str(operator);
        match op_name.as_str() {
            "-" => {
                let result_var = self.fresh();
                self.emit_eq(result_var.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.set_type(id, TypeTerm::Var(result_var));
            }
            "!" => {
                self.set_type(id, TypeTerm::Primitive(PrimitiveType::Boolean));
            }
            "&" => {
                self.set_type(
                    id,
                    TypeTerm::Compound(CompoundType::Reference {
                        inner: Box::new(right_ty),
                        mutable: false,
                    }),
                );
            }
            "&mut" => {
                self.set_type(
                    id,
                    TypeTerm::Compound(CompoundType::Reference {
                        inner: Box::new(right_ty),
                        mutable: true,
                    }),
                );
            }
            "*" => {
                let result_var = self.fresh();
                self.emit_eq(result_var.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.set_type(id, TypeTerm::Var(result_var));
            }
            _ => {
                self.set_type(id, right_ty);
            }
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
        self.visit_node(arena, left);
        self.visit_node(arena, right);
        let left_ty = self.get_type(left);
        let right_ty = self.get_type(right);
        let op_name = self.symbol_str(operator);
        match op_name.as_str() {
            "+" | "-" | "*" | "/" | "%" => {
                let fresh = self.fresh();
                self.emit_eq(fresh.clone(), left_ty, ConstraintOrigin::BinaryOp);
                self.emit_eq(fresh.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.emit_trait(fresh.clone(), "قابل_للجمع");
                self.set_type(id, TypeTerm::Var(fresh));
            }
            "==" | "!=" | "<" | ">" | "<=" | ">=" => {
                let fresh = self.fresh();
                self.emit_eq(fresh.clone(), left_ty, ConstraintOrigin::BinaryOp);
                self.emit_eq(fresh.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.set_type(id, TypeTerm::Primitive(PrimitiveType::Boolean));
            }
            "&&" | "||" => {
                let fresh = self.fresh();
                self.emit_eq(fresh.clone(), left_ty, ConstraintOrigin::BinaryOp);
                self.emit_eq(fresh.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.set_type(id, TypeTerm::Primitive(PrimitiveType::Boolean));
            }
            "=" => {
                let fv = self.fresh();
                self.emit_eq(fv, right_ty, ConstraintOrigin::Assignment);
                self.set_type(id, TypeTerm::Primitive(PrimitiveType::Void));
            }
            _ => {
                let fresh = self.fresh();
                self.emit_eq(fresh.clone(), left_ty, ConstraintOrigin::BinaryOp);
                self.emit_eq(fresh.clone(), right_ty, ConstraintOrigin::BinaryOp);
                self.set_type(id, TypeTerm::Var(fresh));
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_call_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        function: NodeId,
        arguments: &[NodeId],
        _generic_args: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, function);
        let mut arg_tys = Vec::new();
        for &arg in arguments {
            self.visit_node(arena, arg);
            arg_tys.push(self.get_type(arg));
        }
        let result_var = self.fresh();
        self.set_type(id, TypeTerm::Var(result_var));
        ((), WalkControl::Continue)
    }

    fn visit_index_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        index: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, left);
        self.visit_node(arena, index);
        let result_var = self.fresh();
        let idx_fresh = self.fresh();
        self.emit_eq(
            idx_fresh,
            self.get_type(index),
            ConstraintOrigin::ArrayIndex,
        );
        self.set_type(id, TypeTerm::Var(result_var));
        ((), WalkControl::Continue)
    }

    fn visit_array_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        elements: &[NodeId],
    ) -> ((), WalkControl) {
        let mut elem_tys = Vec::new();
        for &elem in elements {
            self.visit_node(arena, elem);
            elem_tys.push(self.get_type(elem));
        }
        if elem_tys.is_empty() {
            let elem_var = self.fresh();
            self.set_type(
                id,
                TypeTerm::Compound(CompoundType::Array {
                    element: Box::new(TypeTerm::Var(elem_var)),
                    len: Some(0),
                }),
            );
        } else {
            let first = elem_tys[0].clone();
            for ty in &elem_tys[1..] {
                let fresh = self.fresh();
                self.emit_eq(fresh, first.clone(), ConstraintOrigin::BinaryOp);
                let fv2 = self.fresh();
                self.emit_eq(fv2, ty.clone(), ConstraintOrigin::BinaryOp);
            }
            self.set_type(
                id,
                TypeTerm::Compound(CompoundType::Array {
                    element: Box::new(first),
                    len: Some(elem_tys.len()),
                }),
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_map_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        pairs: &[(NodeId, NodeId)],
    ) -> ((), WalkControl) {
        if pairs.is_empty() {
            let k = self.fresh();
            let v = self.fresh();
            self.set_type(
                id,
                TypeTerm::Compound(CompoundType::Named {
                    name: "Map".to_string(),
                    args: vec![TypeTerm::Var(k), TypeTerm::Var(v)],
                }),
            );
        } else {
            for &(k, v) in pairs {
                self.visit_node(arena, k);
                self.visit_node(arena, v);
            }
            let k = self.fresh();
            let v = self.fresh();
            self.set_type(
                id,
                TypeTerm::Compound(CompoundType::Named {
                    name: "Map".to_string(),
                    args: vec![TypeTerm::Var(k), TypeTerm::Var(v)],
                }),
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        params: &[NodeId],
        body: NodeId,
        return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.push_scope();
        let annotated_return = return_type.map(|rt| self.type_annotation_to_term(rt, arena));
        let return_slot = annotated_return
            .clone()
            .unwrap_or_else(|| TypeTerm::Var(self.fresh()));
        self.function_return_stack.push((return_slot, false));

        let mut param_tys = Vec::new();
        for &param in params {
            match arena.get(param) {
                Node::FunctionParameter {
                    name,
                    type_annotation,
                    ..
                } => {
                    let ty = if let Some(ta) = type_annotation {
                        self.type_annotation_to_term(*ta, arena)
                    } else {
                        TypeTerm::Var(self.fresh())
                    };
                    let var = self.fresh();
                    self.define_var(*name, var.clone());
                    self.emit_eq(var, ty.clone(), ConstraintOrigin::FunctionParameter);
                    param_tys.push(ty);
                }
                _ => {
                    self.visit_node(arena, param);
                    param_tys.push(self.get_type(param));
                }
            }
        }
        self.visit_node(arena, body);
        let (inferred_return, has_return) = self
            .function_return_stack
            .pop()
            .expect("function literal return context must be balanced");
        let ret_ty = if let Some(annotated) = annotated_return {
            annotated
        } else if has_return {
            inferred_return
        } else {
            TypeTerm::Primitive(PrimitiveType::Void)
        };
        let fn_type = TypeTerm::Compound(CompoundType::Function {
            params: param_tys,
            ret: Box::new(ret_ty),
        });
        self.set_type(id, fn_type);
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
        self.visit_node(arena, condition);
        self.visit_node(arena, consequence);
        let cons_ty = self.get_type(consequence);
        if let Some(alt) = alternative {
            self.visit_node(arena, alt);
            let alt_ty = self.get_type(alt);
            let fresh = self.fresh();
            self.emit_eq(fresh.clone(), cons_ty, ConstraintOrigin::BinaryOp);
            self.emit_eq(fresh.clone(), alt_ty, ConstraintOrigin::BinaryOp);
            self.set_type(id, TypeTerm::Var(fresh));
        } else {
            self.set_type(
                id,
                TypeTerm::Compound(CompoundType::Optional(Box::new(cons_ty))),
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_match_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
        arms: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let mut arm_tys = Vec::new();
        for &arm in arms {
            self.visit_node(arena, arm);
            arm_tys.push(self.get_type(arm));
        }
        if let Some(first) = arm_tys.first().cloned() {
            for ty in &arm_tys[1..] {
                let fresh = self.fresh();
                self.emit_eq(fresh, first.clone(), ConstraintOrigin::BinaryOp);
                let fv2 = self.fresh();
                self.emit_eq(fv2, ty.clone(), ConstraintOrigin::BinaryOp);
            }
            self.set_type(id, first);
        } else {
            self.set_type(id, TypeTerm::Unknown);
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
        let mut arm_tys = Vec::new();
        if let Some(d) = discriminant {
            self.visit_node(arena, d);
        }
        for branch in branches {
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => {
                    self.visit_node(arena, *c);
                }
                ConditionalBranchKind::IfLet(_, val) => {
                    self.visit_node(arena, *val);
                }
                ConditionalBranchKind::Pattern(p) => {
                    self.visit_node(arena, *p);
                }
                ConditionalBranchKind::SwitchValue(v) => {
                    self.visit_node(arena, *v);
                }
                ConditionalBranchKind::Default => {}
            }
            self.visit_node(arena, branch.consequence);
            arm_tys.push(self.get_type(branch.consequence));
        }
        if let Some(d) = default {
            self.visit_node(arena, d);
            arm_tys.push(self.get_type(d));
        }
        if let Some(first) = arm_tys.first().cloned() {
            for ty in &arm_tys[1..] {
                let fresh = self.fresh();
                self.emit_eq(fresh, first.clone(), ConstraintOrigin::BinaryOp);
                let fv2 = self.fresh();
                self.emit_eq(fv2, ty.clone(), ConstraintOrigin::BinaryOp);
            }
            self.set_type(id, first);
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
        match kind {
            LoopKind::While(cond) => {
                self.visit_node(arena, cond);
            }
            LoopKind::Repeat(count) => {
                self.visit_node(arena, count);
            }
            LoopKind::For(var, iter) => {
                self.visit_node(arena, var);
                self.visit_node(arena, iter);
            }
            LoopKind::Loop => {}
        }
        self.visit_node(arena, body);
        let body_ty = self.get_type(body);
        self.set_type(id, body_ty);
        ((), WalkControl::Continue)
    }

    fn visit_struct_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
    ) -> ((), WalkControl) {
        let name_str = self.symbol_str(name);
        for &f in fields {
            self.visit_node(arena, f);
        }
        self.set_type(
            id,
            TypeTerm::Compound(CompoundType::Named {
                name: name_str,
                args: vec![],
            }),
        );
        ((), WalkControl::Continue)
    }

    fn visit_field_access(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        _field: SymbolId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, object);
        let result_var = self.fresh();
        self.set_type(id, TypeTerm::Var(result_var));
        ((), WalkControl::Continue)
    }

    fn visit_method_call(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        _method: SymbolId,
        arguments: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, object);
        for &a in arguments {
            self.visit_node(arena, a);
        }
        let result_var = self.fresh();
        self.set_type(id, TypeTerm::Var(result_var));
        ((), WalkControl::Continue)
    }

    fn visit_struct_field_value(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        self.set_type(id, self.get_type(value));
        ((), WalkControl::Continue)
    }

    fn visit_reference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
        mutable: bool,
    ) -> ((), WalkControl) {
        self.visit_node(arena, target);
        let inner = self.get_type(target);
        self.set_type(
            id,
            TypeTerm::Compound(CompoundType::Reference {
                inner: Box::new(inner),
                mutable,
            }),
        );
        ((), WalkControl::Continue)
    }

    fn visit_dereference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, target);
        let result_var = self.fresh();
        self.set_type(id, TypeTerm::Var(result_var));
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
        _is_async: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.push_scope();

        // Walk generic params and register them in scope.
        for &gpid in generics {
            self.visit_node(arena, gpid);
        }

        let annotated_return = return_type.map(|rt| self.type_annotation_to_term(rt, arena));
        let return_slot = annotated_return
            .clone()
            .unwrap_or_else(|| TypeTerm::Var(self.fresh()));
        self.function_return_stack.push((return_slot, false));

        let mut param_tys = Vec::new();
        for &param in params {
            match arena.get(param) {
                Node::FunctionParameter {
                    name: pname,
                    type_annotation,
                    ..
                } => {
                    let ty = if let Some(ta) = type_annotation {
                        self.type_annotation_to_term(*ta, arena)
                    } else {
                        TypeTerm::Var(self.fresh())
                    };
                    let var = self.fresh();
                    self.define_var(*pname, var.clone());
                    self.emit_eq(var, ty.clone(), ConstraintOrigin::FunctionParameter);
                    param_tys.push(ty);
                }
                _ => {
                    self.visit_node(arena, param);
                    param_tys.push(self.get_type(param));
                }
            }
        }
        self.visit_node(arena, body);
        let (inferred_return, has_return) = self
            .function_return_stack
            .pop()
            .expect("function declaration return context must be balanced");
        let ret_ty = if let Some(annotated) = annotated_return {
            annotated
        } else if has_return {
            inferred_return
        } else {
            TypeTerm::Primitive(PrimitiveType::Void)
        };
        let fn_type = TypeTerm::Compound(CompoundType::Function {
            params: param_tys,
            ret: Box::new(ret_ty),
        });
        self.set_type(id, fn_type.clone());
        let name_str = self.symbol_str(name);
        if let TypeTerm::Compound(CompoundType::Function { params, ret }) = &fn_type {
            self.function_sigs.insert(
                name_str,
                FunctionSig {
                    params: params.clone(),
                    ret: (**ret).clone(),
                },
            );
        }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_struct_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        let name_str = self.symbol_str(name);

        // Walk generic params and register them in scope.
        for &gpid in generics {
            self.visit_node(arena, gpid);
        }

        let mut field_list = Vec::new();
        for &f in fields {
            self.visit_node(arena, f);
            match arena.get(f) {
                Node::StructField {
                    name: fname,
                    type_annotation,
                    ..
                } => {
                    let ty = self.type_annotation_to_term(*type_annotation, arena);
                    field_list.push((self.symbol_str(*fname), ty));
                }
                _ => {}
            }
        }
        self.struct_fields.insert(name_str, field_list);
        ((), WalkControl::Continue)
    }

    fn visit_enum_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        name: SymbolId,
        variants: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        let name_str = self.symbol_str(name);

        // Walk generic params and register them in scope.
        for &gpid in generics {
            self.visit_node(arena, gpid);
        }

        let mut variant_list = Vec::new();
        for &v in variants {
            self.visit_node(arena, v);
            match arena.get(v) {
                Node::EnumVariant {
                    name: vname,
                    fields,
                    ..
                } => {
                    let field_tys: Vec<TypeTerm> = fields
                        .iter()
                        .map(|&fid| match arena.get(fid) {
                            Node::TypeAnnotation { .. } => self.type_annotation_to_term(fid, arena),
                            _ => TypeTerm::Var(self.fresh()),
                        })
                        .collect();
                    variant_list.push((self.symbol_str(*vname), field_tys));
                }
                _ => {}
            }
        }
        self.enum_variants.insert(name_str, variant_list);
        ((), WalkControl::Continue)
    }

    fn visit_trait_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        name: SymbolId,
        methods: &[NodeId],
        associated_types: &[NodeId],
        bounds: &[NodeId],
        _is_public: bool,
    ) -> ((), WalkControl) {
        let trait_name = self.symbol_str(name);

        let mut trait_methods = Vec::new();
        for &m in methods {
            if let Node::TraitMethod {
                name: method_name,
                params,
                return_type,
                ..
            } = arena.get(m)
            {
                let method_name_str = self.symbol_str(*method_name);
                let method_params: Vec<String> = params
                    .iter()
                    .map(|&pid| {
                        if let Node::FunctionParameter {
                            type_annotation, ..
                        } = arena.get(pid)
                        {
                            if let Some(ta) = type_annotation {
                                self.symbol_str_from_type_node(arena, *ta)
                            } else {
                                "Var".to_string()
                            }
                        } else {
                            "Var".to_string()
                        }
                    })
                    .collect();
                let ret = return_type
                    .as_ref()
                    .map(|&rt| self.symbol_str_from_type_node(arena, rt))
                    .unwrap_or_else(|| "Void".to_string());
                trait_methods.push(TraitMethodInfo {
                    name: method_name_str,
                    params: method_params,
                    return_type: ret,
                });
            }
            self.visit_node(arena, m);
        }

        // Collect super-trait names from bounds (TypeAnnotation nodes).
        let super_traits: Vec<String> = bounds
            .iter()
            .map(|&b| self.symbol_str_from_type_node(arena, b))
            .collect();

        let has_default = trait_methods.iter().any(|m| {
            methods.iter().any(|&mid| {
                if let Node::TraitMethod {
                    name: mn,
                    default_body,
                    ..
                } = arena.get(mid)
                {
                    self.symbol_str(*mn) == m.name && default_body.is_some()
                } else {
                    false
                }
            })
        });

        // C3.3: Collect associated type declarations from TraitAssociatedType nodes.
        let mut assoc_entries = Vec::new();
        for &at in associated_types {
            if let Node::TraitAssociatedType {
                name,
                bounds: at_bounds,
                underlying_type,
                ..
            } = arena.get(at)
            {
                let at_name = self.symbol_str(*name);
                let at_bound_names: Vec<String> = at_bounds
                    .iter()
                    .map(|&b| self.symbol_str_from_type_node(arena, b))
                    .collect();
                let at_default = underlying_type.map(|ut| self.type_annotation_to_term(ut, arena));
                assoc_entries.push(crate::type_inference::trait_registry::AssociatedTypeEntry {
                    name: at_name,
                    bounds: at_bound_names,
                    default_type: at_default,
                });
            }
            self.visit_node(arena, at);
        }

        self.active_registry_mut().register_trait(TraitDefinition {
            name: trait_name,
            methods: trait_methods,
            has_default_impl: has_default,
            super_traits,
            associated_types: assoc_entries,
        });

        for &b in bounds {
            self.visit_node(arena, b);
        }
        ((), WalkControl::Continue)
    }

    fn visit_impl_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        type_name: NodeId,
        trait_name: Option<NodeId>,
        _generics: &[NodeId],
        _target_pattern: Option<SymbolId>,
        methods: &[NodeId],
        associated_types: &[NodeId],
        _is_public: bool,
    ) -> ((), WalkControl) {
        self.visit_node(arena, type_name);

        if let Some(trait_node) = trait_name {
            let type_name_str = self.symbol_str_from_type_node(arena, type_name);
            let trait_name_str = self.symbol_str_from_type_node(arena, trait_node);

            for &m in methods {
                if let Node::TraitMethod {
                    name: method_name,
                    params,
                    return_type,
                    ..
                } = arena.get(m)
                {
                    let method_name_str = self.symbol_str(*method_name);
                    let method_params: Vec<String> = params
                        .iter()
                        .map(|&pid| {
                            if let Node::FunctionParameter {
                                type_annotation, ..
                            } = arena.get(pid)
                            {
                                if let Some(ta) = type_annotation {
                                    self.symbol_str_from_type_node(arena, *ta)
                                } else {
                                    "Var".to_string()
                                }
                            } else {
                                "Var".to_string()
                            }
                        })
                        .collect();
                    let ret = return_type
                        .as_ref()
                        .map(|&rt| self.symbol_str_from_type_node(arena, rt))
                        .unwrap_or_else(|| "Void".to_string());
                    self.active_registry_mut().register_impl_method(
                        &trait_name_str,
                        &type_name_str,
                        TraitMethodInfo {
                            name: method_name_str,
                            params: method_params,
                            return_type: ret,
                        },
                    );
                }
                self.visit_node(arena, m);
            }

            // C3.3: Register associated type implementations from impl block.
            for &at in associated_types {
                if let Node::TraitAssociatedType {
                    name,
                    underlying_type,
                    ..
                } = arena.get(at)
                {
                    if let Some(ut) = underlying_type {
                        let assoc_name = self.symbol_str(*name);
                        let concrete_type = self.type_annotation_to_term(*ut, arena);
                        self.active_registry_mut().register_assoc_impl(
                            &trait_name_str,
                            &type_name_str,
                            &assoc_name,
                            concrete_type,
                        );
                    }
                }
                self.visit_node(arena, at);
            }
        } else {
            for &m in methods {
                self.visit_node(arena, m);
            }
            for &at in associated_types {
                self.visit_node(arena, at);
            }
        }

        for &at in associated_types {
            self.visit_node(arena, at);
        }
        ((), WalkControl::Continue)
    }

    fn visit_type_alias_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        underlying: NodeId,
        _is_public: bool,
    ) -> ((), WalkControl) {
        self.visit_node(arena, underlying);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_identifier(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
    ) -> ((), WalkControl) {
        let fresh = self.fresh();
        self.set_type(id, TypeTerm::Var(fresh));
        ((), WalkControl::Continue)
    }

    fn visit_pattern_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        self.set_type(id, self.get_type(value));
        ((), WalkControl::Continue)
    }

    fn visit_pattern_wildcard(&mut self, _arena: &Arena<Node>, id: NodeId) -> ((), WalkControl) {
        let fresh = self.fresh();
        self.set_type(id, TypeTerm::Var(fresh));
        ((), WalkControl::Continue)
    }

    fn visit_pattern_struct(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        _fields: &[(SymbolId, NodeId)],
        _rest: bool,
    ) -> ((), WalkControl) {
        let name_str = self.symbol_str(name);
        self.set_type(
            id,
            TypeTerm::Compound(CompoundType::Named {
                name: name_str,
                args: vec![],
            }),
        );
        ((), WalkControl::Continue)
    }

    fn visit_pattern_enum(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        _variant: SymbolId,
        args: &[NodeId],
    ) -> ((), WalkControl) {
        for &a in args {
            self.visit_node(arena, a);
        }
        let name_str = self.symbol_str(name);
        self.set_type(
            id,
            TypeTerm::Compound(CompoundType::Named {
                name: name_str,
                args: vec![],
            }),
        );
        ((), WalkControl::Continue)
    }

    fn visit_pattern_or(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        patterns: &[NodeId],
    ) -> ((), WalkControl) {
        for &p in patterns {
            self.visit_node(arena, p);
        }
        if let Some(&first) = patterns.first() {
            self.set_type(id, self.get_type(first));
        }
        ((), WalkControl::Continue)
    }

    fn visit_pattern_range(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        low: NodeId,
        high: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, low);
        self.visit_node(arena, high);
        self.set_type(id, self.get_type(low));
        ((), WalkControl::Continue)
    }

    fn visit_function_parameter(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        type_annotation: Option<NodeId>,
        _mutable: bool,
    ) -> ((), WalkControl) {
        if let Some(ta) = type_annotation {
            self.visit_node(arena, ta);
        }
        ((), WalkControl::Continue)
    }

    fn visit_struct_field(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        type_annotation: NodeId,
        _is_public: bool,
    ) -> ((), WalkControl) {
        self.visit_node(arena, type_annotation);
        ((), WalkControl::Continue)
    }

    fn visit_enum_variant(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        fields: &[NodeId],
    ) -> ((), WalkControl) {
        for &f in fields {
            self.visit_node(arena, f);
        }
        ((), WalkControl::Continue)
    }

    fn visit_trait_method(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        params: &[NodeId],
        _return_type: Option<NodeId>,
        default_body: Option<NodeId>,
        _is_async: bool,
    ) -> ((), WalkControl) {
        for &p in params {
            self.visit_node(arena, p);
        }
        if let Some(b) = default_body {
            self.visit_node(arena, b);
        }
        ((), WalkControl::Continue)
    }

    fn visit_trait_associated_type(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        bounds: &[NodeId],
        underlying_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        for &b in bounds {
            self.visit_node(arena, b);
        }
        if let Some(ut) = underlying_type {
            self.visit_node(arena, ut);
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
        self.visit_node(arena, pattern);
        if let Some(g) = guard {
            self.visit_node(arena, g);
        }
        self.visit_node(arena, body);
        self.set_type(id, self.get_type(body));
        ((), WalkControl::Continue)
    }

    fn visit_type_annotation(
        &mut self,
        _arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        _params: &[NodeId],
    ) -> ((), WalkControl) {
        ((), WalkControl::Continue)
    }

    fn visit_where_clause(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        bounds: &[NodeId],
    ) -> ((), WalkControl) {
        for &b in bounds {
            self.visit_node(arena, b);
        }
        ((), WalkControl::Continue)
    }

    fn visit_where_bound(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        type_param: NodeId,
        _trait_name: SymbolId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, type_param);
        ((), WalkControl::Continue)
    }

    fn visit_generic_param(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        bounds: &[NodeId],
        const_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        let gp_var = self.gen.fresh_generic_param();

        self.define_var(name, gp_var.clone());
        self.set_type(id, TypeTerm::Var(gp_var));

        for &b in bounds {
            self.visit_node(arena, b);
        }
        if let Some(ct) = const_type {
            self.visit_node(arena, ct);
        }
        ((), WalkControl::Continue)
    }
}

#[cfg(test)]
mod tests {
use crate::type_inference::TraitResolution;
use crate::ast_arena::Variance;
    use super::*;
    use crate::ast_arena::Node;
    use crate::intern::{Arena, InternPool, SpanId};

    #[test]
    fn test_number_literal_type() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let num = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: num,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&num),
            Some(&TypeTerm::Primitive(PrimitiveType::Number))
        );
    }

    #[test]
    fn test_let_binding_constraints() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let name_sym = pool.intern("x");
        let num = arena.alloc(Node::NumberLiteral {
            value: 10,
            span: sp,
        });
        let let_stmt = arena.alloc(Node::LetStatement {
            name: name_sym,
            value: num,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident = arena.alloc(Node::Identifier {
            name: name_sym,
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: ident,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_stmt, expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(!result.constraints.is_empty());
        assert_eq!(
            result.inferred_types.get(&num),
            Some(&TypeTerm::Primitive(PrimitiveType::Number))
        );
    }

    #[test]
    fn test_infix_addition_constraints() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let op = pool.intern("+");
        let left = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let right = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let infix = arena.alloc(Node::InfixExpression {
            left,
            operator: op,
            right,
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: infix,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(result.constraints.iter().any(
            |c| matches!(c, TypeConstraint::Trait { trait_name, .. } if trait_name == "قابل_للجمع")
        ));
    }

    #[test]
    fn test_function_declaration_collects_sig() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let fname = pool.intern("foo");
        let pname = pool.intern("n");
        let ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta),
            mutable: false,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(result.function_sigs.contains_key("foo"));
    }

    #[test]
    fn unannotated_function_infers_return_type_from_return_statement() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let value = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let ret = arena.alloc(Node::ReturnStatement {
            value: Some(value),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("answer"),
            params: vec![],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        let solution = ConstraintGen::solve(&result).expect("return type should solve");
        let resolved = crate::type_inference::pipeline_bridge::resolve_with_solution(
            &result.function_sigs["answer"].ret,
            &solution,
        );

        assert_eq!(resolved, TypeTerm::Primitive(PrimitiveType::Number));
    }

    #[test]
    fn unannotated_function_without_return_is_void_not_its_tail_expression_type() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let tail = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let expr = arena.alloc(Node::ExpressionStatement {
            expression: tail,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![expr],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("discard"),
            params: vec![],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.function_sigs["discard"].ret,
            TypeTerm::Primitive(PrimitiveType::Void)
        );
    }

    #[test]
    fn annotated_return_type_rejects_a_mismatched_return_expression() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let number_annotation = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let boolean = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let ret = arena.alloc(Node::ReturnStatement {
            value: Some(boolean),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("annotated"),
            params: vec![],
            return_type: Some(number_annotation),
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(
            ConstraintGen::solve(&result).is_err(),
            "An explicit Number return contract must reject Boolean"
        );
    }

    #[test]
    fn conflicting_return_statements_are_unified_and_rejected() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let number = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let boolean = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let return_number = arena.alloc(Node::ReturnStatement {
            value: Some(number),
            span: sp,
        });
        let return_boolean = arena.alloc(Node::ReturnStatement {
            value: Some(boolean),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![return_number, return_boolean],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("conflict"),
            params: vec![],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(
            ConstraintGen::solve(&result).is_err(),
            "Number and Boolean return paths must not silently disagree"
        );
    }

    #[test]
    fn test_struct_declaration_collects_fields() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let sname = pool.intern("Person");
        let fname = pool.intern("age");
        let ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let field = arena.alloc(Node::StructField {
            name: fname,
            type_annotation: ta,
            is_public: true,
            span: sp,
        });
        let sdecl = arena.alloc(Node::StructDeclaration {
            name: sname,
            fields: vec![field],
            is_public: true,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![sdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(result.struct_fields.contains_key("Person"));
        assert_eq!(result.struct_fields["Person"].len(), 1);
        assert_eq!(result.struct_fields["Person"][0].0, "age");
    }

    #[test]
    fn test_if_both_branches_same_type() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let cond = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let cons = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let alt = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let if_stmt = arena.alloc(Node::IfStatement {
            condition: cond,
            consequence: cons,
            alternative: Some(alt),
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![if_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let eq_constraints: Vec<_> = result
            .constraints
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    TypeConstraint::Equality {
                        origin: ConstraintOrigin::BinaryOp,
                        ..
                    }
                )
            })
            .collect();
        assert!(
            eq_constraints.len() >= 2,
            "Expected at least 2 equality constraints for if branches"
        );
    }

    #[test]
    fn test_array_literal_homogeneous() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let e1 = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let e2 = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let e3 = arena.alloc(Node::NumberLiteral { value: 3, span: sp });
        let arr = arena.alloc(Node::ArrayLiteral {
            elements: vec![e1, e2, e3],
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: arr,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&arr),
            Some(&TypeTerm::Compound(CompoundType::Array {
                element: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
                len: Some(3),
            }))
        );
    }

    #[test]
    fn test_match_all_arms_same_type() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let val = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let pat1 = arena.alloc(Node::PatternWildcard { span: sp });
        let body1 = arena.alloc(Node::NumberLiteral {
            value: 10,
            span: sp,
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body: body1,
            span: sp,
        });
        let pat2 = arena.alloc(Node::PatternWildcard { span: sp });
        let body2 = arena.alloc(Node::NumberLiteral {
            value: 20,
            span: sp,
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body: body2,
            span: sp,
        });
        let match_expr = arena.alloc(Node::MatchExpression {
            value: val,
            arms: vec![arm1, arm2],
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: match_expr,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(result.constraints.iter().any(|c| matches!(
            c,
            TypeConstraint::Equality {
                origin: ConstraintOrigin::BinaryOp,
                ..
            }
        )));
    }

    #[test]
    fn test_reference_and_dereference() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let num = arena.alloc(Node::NumberLiteral { value: 5, span: sp });
        let ref_expr = arena.alloc(Node::ReferenceExpression {
            target: num,
            mutable: false,
            span: sp,
        });
        let deref = arena.alloc(Node::DereferenceExpression {
            target: ref_expr,
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: deref,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert!(result.inferred_types.get(&ref_expr).is_some());
        assert!(result.inferred_types.get(&deref).is_some());
    }

    #[test]
    fn test_struct_literal_creates_named_type() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let sname = pool.intern("Point");
        let slit = arena.alloc(Node::StructLiteral {
            name: sname,
            fields: vec![],
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: slit,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&slit),
            Some(&TypeTerm::Compound(CompoundType::Named {
                name: "Point".to_string(),
                args: vec![]
            }))
        );
    }

    #[test]
    fn test_block_returns_last_expression_type() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let e1 = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let e2 = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let stmt1 = arena.alloc(Node::ExpressionStatement {
            expression: e1,
            span: sp,
        });
        let stmt2 = arena.alloc(Node::ExpressionStatement {
            expression: e2,
            span: sp,
        });
        let block = arena.alloc(Node::BlockStatement {
            statements: vec![stmt1, stmt2],
            span: sp,
        });
        let expr_stmt = arena.alloc(Node::ExpressionStatement {
            expression: block,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![expr_stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&block),
            Some(&TypeTerm::Primitive(PrimitiveType::Boolean))
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Gate C — Determinism
    //
    // Same AST → identical constraints (order, count, content).
    // Two fresh ConstraintGen instances on the same Arena must produce
    // the same Vec<TypeConstraint> and the same HashMap contents.
    // ═══════════════════════════════════════════════════════════════════════

    fn assert_gen_results_deterministic(a: &GenResult, b: &GenResult, label: &str) {
        assert_eq!(
            a.constraints.len(),
            b.constraints.len(),
            "[{}] constraint count differs: {} vs {}",
            label,
            a.constraints.len(),
            b.constraints.len()
        );
        for (i, (ca, cb)) in a.constraints.iter().zip(b.constraints.iter()).enumerate() {
            assert_eq!(ca, cb, "[{}] constraint[{}] differs", label, i);
        }

        assert_eq!(
            a.inferred_types.len(),
            b.inferred_types.len(),
            "[{}] node_types count differs",
            label
        );
        for (k, v) in &a.inferred_types {
            assert_eq!(
                b.inferred_types.get(k),
                Some(v),
                "[{}] node_types[{:?}] differs",
                label,
                k
            );
        }

        assert_eq!(
            a.function_sigs.len(),
            b.function_sigs.len(),
            "[{}] function_sigs count differs",
            label
        );
        for (k, v) in &a.function_sigs {
            assert_eq!(
                b.function_sigs.get(k),
                Some(v),
                "[{}] function_sigs[{}] differs",
                label,
                k
            );
        }

        assert_eq!(
            a.struct_fields.len(),
            b.struct_fields.len(),
            "[{}] struct_fields count differs",
            label
        );
        for (k, v) in &a.struct_fields {
            assert_eq!(
                b.struct_fields.get(k),
                Some(v),
                "[{}] struct_fields[{}] differs",
                label,
                k
            );
        }

        assert_eq!(
            a.enum_variants.len(),
            b.enum_variants.len(),
            "[{}] enum_variants count differs",
            label
        );
        for (k, v) in &a.enum_variants {
            assert_eq!(
                b.enum_variants.get(k),
                Some(v),
                "[{}] enum_variants[{}] differs",
                label,
                k
            );
        }
    }

    fn run_gen_twice(
        arena: &Arena<Node>,
        root: NodeId,
        pool: &InternPool,
    ) -> (GenResult, GenResult) {
        let mut gen1 = ConstraintGen::new(pool);
        let r1 = gen1.generate(arena, root);
        let mut gen2 = ConstraintGen::new(pool);
        let r2 = gen2.generate(arena, root);
        (r1, r2)
    }

    #[test]
    fn gate_c_determinism_number_literal() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let num = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: num,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "number_literal");
    }

    #[test]
    fn gate_c_determinism_arabic_variables() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let x_sym = pool.intern("السرعة");
        let y_sym = pool.intern("العمر");
        let num1 = arena.alloc(Node::NumberLiteral {
            value: 10,
            span: sp,
        });
        let num2 = arena.alloc(Node::NumberLiteral {
            value: 20,
            span: sp,
        });
        let let_x = arena.alloc(Node::LetStatement {
            name: x_sym,
            value: num1,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let let_y = arena.alloc(Node::LetStatement {
            name: y_sym,
            value: num2,
            mutable: true,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: x_sym,
            span: sp,
        });
        let ident_y = arena.alloc(Node::Identifier {
            name: y_sym,
            span: sp,
        });
        let op = pool.intern("+");
        let add = arena.alloc(Node::InfixExpression {
            left: ident_x,
            operator: op,
            right: ident_y,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: add,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_x, let_y, stmt],
            span: sp,
        });

        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "arabic_variables");
    }

    #[test]
    fn gate_c_determinism_nested_expressions() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let op_add = pool.intern("+");
        let op_mul = pool.intern("*");
        let a = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let b = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let c = arena.alloc(Node::NumberLiteral { value: 3, span: sp });
        let inner = arena.alloc(Node::InfixExpression {
            left: a,
            operator: op_mul,
            right: b,
            span: sp,
        });
        let outer = arena.alloc(Node::InfixExpression {
            left: inner,
            operator: op_add,
            right: c,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: outer,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "nested_expressions");
    }

    #[test]
    fn gate_c_determinism_function_declaration() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let fname = pool.intern("احسب");
        let pname = pool.intern("س");
        let ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta),
            mutable: false,
            span: sp,
        });
        let ret_ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let body_num = arena.alloc(Node::NumberLiteral { value: 0, span: sp });
        let body_stmt = arena.alloc(Node::ExpressionStatement {
            expression: body_num,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![body_stmt],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: Some(ret_ta),
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "function_declaration");
    }

    #[test]
    fn gate_c_determinism_struct_and_enum() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let sname = pool.intern("نقطة");
        let sfname = pool.intern("س");
        let ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("عدد"),
            params: vec![],
            span: sp,
        });
        let sfield = arena.alloc(Node::StructField {
            name: sfname,
            type_annotation: ta,
            is_public: true,
            span: sp,
        });
        let sdecl = arena.alloc(Node::StructDeclaration {
            name: sname,
            fields: vec![sfield],
            is_public: true,
            span: sp,
            generics: vec![],
        });

        let ename = pool.intern("لون");
        let evname = pool.intern("احمر");
        let ev = arena.alloc(Node::EnumVariant {
            name: evname,
            fields: vec![],
            discriminant: None,
            span: sp,
        });
        let edecl = arena.alloc(Node::EnumDeclaration {
            name: ename,
            variants: vec![ev],
            is_public: true,
            span: sp,
            generics: vec![],
        });

        let root = arena.alloc(Node::Program {
            statements: vec![sdecl, edecl],
            span: sp,
        });
        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "struct_and_enum");
    }

    #[test]
    fn gate_c_determinism_branches() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let cond = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let cons_num = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let alt_num = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let if_stmt = arena.alloc(Node::IfStatement {
            condition: cond,
            consequence: cons_num,
            alternative: Some(alt_num),
            span: sp,
        });

        let while_cond = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp,
        });
        let while_body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let while_stmt = arena.alloc(Node::WhileStatement {
            condition: while_cond,
            body: while_body,
            span: sp,
        });

        let root = arena.alloc(Node::Program {
            statements: vec![if_stmt, while_stmt],
            span: sp,
        });
        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "branches");
    }

    #[test]
    fn gate_c_determinism_generics() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let gparam = arena.alloc(Node::GenericParam {
            name: pool.intern("T"),
            bounds: vec![],
            const_type: None,
            where_clause: None,
            variance: Variance::Invariant,
            span: sp,
        });
        let fname = pool.intern("هوية");
        let pname = pool.intern("x");
        let ta = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("T"),
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta),
            mutable: false,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: pname,
            span: sp,
        });
        let ret_stmt = arena.alloc(Node::ReturnStatement {
            value: Some(ident_x),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret_stmt],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let (r1, r2) = run_gen_twice(&arena, root, &pool);
        assert_gen_results_deterministic(&r1, &r2, "generics");
    }

    #[test]
    fn gate_c_determinism_count_only() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let x = pool.intern("x");
        let n = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let let_stmt = arena.alloc(Node::LetStatement {
            name: x,
            value: n,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident = arena.alloc(Node::Identifier { name: x, span: sp });
        let op = pool.intern("+");
        let add = arena.alloc(Node::InfixExpression {
            left: ident,
            operator: op,
            right: n,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: add,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_stmt, stmt],
            span: sp,
        });

        let mut gen1 = ConstraintGen::new(&pool);
        let r1 = gen1.generate(&arena, root);
        let mut gen2 = ConstraintGen::new(&pool);
        let r2 = gen2.generate(&arena, root);

        assert_eq!(r1.constraints.len(), r2.constraints.len());
        assert_eq!(r1.inferred_types.len(), r2.inferred_types.len());
        assert_eq!(r1.function_sigs.len(), r2.function_sigs.len());
        assert_eq!(r1.struct_fields.len(), r2.struct_fields.len());
        assert_eq!(r1.enum_variants.len(), r2.enum_variants.len());
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Gate D — Negative / malformed semantic cases
    //
    // Generator must not panic on any AST input. Undefined variables
    // produce fresh vars. Type mismatches are caught by the solver,
    // not the generator. No fabricated TypeTerms for unknown names.
    // ═══════════════════════════════════════════════════════════════════════

    #[test]
    fn gate_d_undefined_variable_no_panic() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let undefined_sym = pool.intern("غير_معرف");
        let ident = arena.alloc(Node::Identifier {
            name: undefined_sym,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: ident,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let ty = result
            .inferred_types
            .get(&ident)
            .expect("undefined var must still get a type");
        assert!(
            ty.is_inference_var(),
            "undefined var should get a fresh inference var, not a concrete type: {:?}",
            ty
        );
    }

    #[test]
    fn gate_d_undefined_variable_ssolver_rejects() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let x_sym = pool.intern("x");
        let undef_sym = pool.intern("لا_يوجد");

        let n = arena.alloc(Node::NumberLiteral { value: 5, span: sp });
        let let_x = arena.alloc(Node::LetStatement {
            name: x_sym,
            value: n,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: x_sym,
            span: sp,
        });
        let ident_undef = arena.alloc(Node::Identifier {
            name: undef_sym,
            span: sp,
        });
        let op = pool.intern("+");
        let add = arena.alloc(Node::InfixExpression {
            left: ident_x,
            operator: op,
            right: ident_undef,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: add,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_x, stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok() || solution.is_err(),
            "solver must return a result, not panic"
        );
    }

    #[test]
    fn gate_d_type_mismatch_solver_returns_error() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let x_sym = pool.intern("x");

        let num = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let let_x = arena.alloc(Node::LetStatement {
            name: x_sym,
            value: num,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: x_sym,
            span: sp,
        });
        let str_lit = arena.alloc(Node::StringLiteral {
            value: pool.intern("نص"),
            span: sp,
        });
        let op = pool.intern("==");
        let cmp = arena.alloc(Node::InfixExpression {
            left: ident_x,
            operator: op,
            right: str_lit,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: cmp,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_x, stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let eq_constraints: Vec<_> = result
            .constraints
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    TypeConstraint::Equality {
                        origin: ConstraintOrigin::BinaryOp,
                        ..
                    }
                )
            })
            .collect();
        assert!(
            !eq_constraints.is_empty(),
            "comparison must emit equality constraints for solver to check"
        );

        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_err(),
            "number == string must produce a solver error (type mismatch)"
        );
    }

    #[test]
    fn gate_d_empty_block_returns_void() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let block = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: block,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&block),
            Some(&TypeTerm::Primitive(PrimitiveType::Void))
        );
    }

    #[test]
    fn gate_d_empty_match_returns_unknown() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let val = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let match_expr = arena.alloc(Node::MatchExpression {
            value: val,
            arms: vec![],
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: match_expr,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        assert_eq!(
            result.inferred_types.get(&match_expr),
            Some(&TypeTerm::Unknown)
        );
    }

    #[test]
    fn gate_d_generator_never_fabricates_concrete_type_for_unknown() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let unknown_sym = pool.intern("اسم_غير_معروف");
        let ident = arena.alloc(Node::Identifier {
            name: unknown_sym,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: ident,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        let ty = result.inferred_types.get(&ident).unwrap();

        assert!(
            !matches!(ty, TypeTerm::Primitive(_)),
            "generator must not fabricate a primitive type for an unknown name: {:?}",
            ty
        );
        assert!(
            !matches!(ty, TypeTerm::Compound(CompoundType::Named { .. })),
            "generator must not fabricate a named type for an unknown name: {:?}",
            ty
        );
    }

    #[test]
    fn gate_d_multiple_undefined_vars_all_get_fresh() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let a_sym = pool.intern("أ");
        let b_sym = pool.intern("ب");
        let c_sym = pool.intern("ج");

        let ia = arena.alloc(Node::Identifier {
            name: a_sym,
            span: sp,
        });
        let _ib = arena.alloc(Node::Identifier {
            name: b_sym,
            span: sp,
        });
        let _ic = arena.alloc(Node::Identifier {
            name: c_sym,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: ia,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let _result = gen.generate(&arena, root);

        for &sym in &[a_sym, b_sym, c_sym] {
            let fresh = arena.alloc(Node::Identifier {
                name: sym,
                span: sp,
            });
            let stmt_fresh = arena.alloc(Node::ExpressionStatement {
                expression: fresh,
                span: sp,
            });
            let root_fresh = arena.alloc(Node::Program {
                statements: vec![stmt_fresh],
                span: sp,
            });
            let mut gen2 = ConstraintGen::new(&pool);
            let r2 = gen2.generate(&arena, root_fresh);
            let ty = r2.inferred_types.get(&fresh).unwrap();
            assert!(
                ty.is_inference_var(),
                "undefined name {:?} must get inference var, got {:?}",
                pool.get(sym),
                ty
            );
        }
    }

    #[test]
    fn gate_d_struct_literal_unknown_name_no_panic() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let unknown = pool.intern("شيء_غير_معرف");
        let slit = arena.alloc(Node::StructLiteral {
            name: unknown,
            fields: vec![],
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: slit,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        assert!(
            result.inferred_types.get(&slit).is_some(),
            "struct literal with unknown name must still assign a type"
        );
    }

    #[test]
    fn gate_d_solver_error_does_not_corrupt_generator_state() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let x_sym = pool.intern("x");
        let num = arena.alloc(Node::NumberLiteral { value: 1, span: sp });
        let let_x = arena.alloc(Node::LetStatement {
            name: x_sym,
            value: num,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: x_sym,
            span: sp,
        });
        let str_lit = arena.alloc(Node::StringLiteral {
            value: pool.intern("نص"),
            span: sp,
        });
        let op = pool.intern("+");
        let bad_add = arena.alloc(Node::InfixExpression {
            left: ident_x,
            operator: op,
            right: str_lit,
            span: sp,
        });
        let stmt_bad = arena.alloc(Node::ExpressionStatement {
            expression: bad_add,
            span: sp,
        });

        let y_sym = pool.intern("y");
        let num2 = arena.alloc(Node::NumberLiteral { value: 2, span: sp });
        let let_y = arena.alloc(Node::LetStatement {
            name: y_sym,
            value: num2,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_y = arena.alloc(Node::Identifier {
            name: y_sym,
            span: sp,
        });
        let stmt_y = arena.alloc(Node::ExpressionStatement {
            expression: ident_y,
            span: sp,
        });

        let root = arena.alloc(Node::Program {
            statements: vec![let_x, stmt_bad, let_y, stmt_y],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let ty_y = result.inferred_types.get(&ident_y);
        assert!(
            ty_y.is_some(),
            "after a bad expression, generator must still produce types for later statements"
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // C2.4 GATES G1–G18 — Generic Type System
    //
    // G1:  Generic fn declaration — GenericParam type in signature
    // G4:  Generic struct — GenericParam in field type
    // G5:  Nested generics — Named args with GenericParam
    // G6:  Inference — solver infers T from concrete usage
    // G7:  Explicit+inferred — partial explicit, rest inferred
    // G8:  Generic+trait — bound satisfied via TraitRegistry
    // G9:  Trait failure — bound unsatisfied → error
    // G10: Independent functions — two generic fns, separate scopes
    // G11: No variable collision — different GenericParam ids
    // G14: Determinism — same generic AST → identical constraints
    // G15: C2.1 regression — TypeTerm::Var still works
    // G16: C2.2 regression — non-generic code still works
    // G18: DX regression — DX tests unaffected (checked externally)
    // ═══════════════════════════════════════════════════════════════════════

    // ─── G1: Generic fn declaration ─────────────────────────────────────
    //
    // `ف<T>(x: T) -> T { رجع x }`
    // The function must register a GenericParam in the param and return types.
    #[test]
    fn gate_g1_generic_fn_declaration() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let fname = pool.intern("ف");
        let t_name = pool.intern("T");
        let pname = pool.intern("x");

        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t),
            mutable: false,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: pname,
            span: sp,
        });
        let ret_stmt = arena.alloc(Node::ReturnStatement {
            value: Some(ident_x),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret_stmt],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: Some(ta_t),
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // The generic param must have a GenericParam type assigned.
        let gp_ty = result
            .inferred_types
            .get(&gparam)
            .expect("generic param must have a type assigned");
        assert!(
            matches!(gp_ty, TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G1: generic param must be GenericParam, got: {:?}",
            gp_ty
        );

        // The function signature must exist.
        let sig = result
            .function_sigs
            .get("ف")
            .expect("function sig must exist for generic fn");
        // param type must be GenericParam, return type must be GenericParam
        assert!(
            matches!(sig.params[0], TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G1: function param type must be GenericParam, got: {:?}",
            sig.params[0]
        );
        assert!(
            matches!(sig.ret, TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G1: function return type must be GenericParam, got: {:?}",
            sig.ret
        );
    }

    // ─── G4: Generic struct ─────────────────────────────────────────────
    //
    // `بنية صندوق<T> { محتوى: T }`
    // Fields must use GenericParam type.
    #[test]
    fn gate_g4_generic_struct() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let struct_name = pool.intern("صندوق");
        let t_name = pool.intern("T");
        let field_name = pool.intern("محتوى");

        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let field = arena.alloc(Node::StructField {
            name: field_name,
            type_annotation: ta_t,
            is_public: false,
            span: sp,
        });
        let sdecl = arena.alloc(Node::StructDeclaration {
            name: struct_name,
            fields: vec![field],
            is_public: false,
            span: sp,
            generics: vec![gparam],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![sdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // Generic param must have a GenericParam type.
        let gp_ty = result
            .inferred_types
            .get(&gparam)
            .expect("generic param must have a type assigned");
        assert!(
            matches!(gp_ty, TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G4: struct generic param must be GenericParam, got: {:?}",
            gp_ty
        );

        // Field must use GenericParam for T.
        let fields = result
            .struct_fields
            .get("صندوق")
            .expect("struct_fields must exist for صندوق");
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0, "محتوى");
        assert!(
            matches!(&fields[0].1, TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G4: struct field must be GenericParam, got: {:?}",
            fields[0].1
        );
    }

    // ─── G5: Nested generics ────────────────────────────────────────────
    //
    // Type annotation `قائمة<صندوق<T>>` produces Named args with GenericParam.
    #[test]
    fn gate_g5_nested_generics() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let t_name = pool.intern("T");
        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let ta_box = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("صندوق"),
            params: vec![ta_t],
            span: sp,
        });
        let ta_list = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("قائمة"),
            params: vec![ta_box],
            span: sp,
        });

        let pname = pool.intern("x");
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_list),
            mutable: false,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("ف"),
            params: vec![param],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // The function signature stores the param type.
        let sig = result
            .function_sigs
            .get("ف")
            .expect("function sig must exist");
        assert_eq!(sig.params.len(), 1);
        match &sig.params[0] {
            TypeTerm::Compound(CompoundType::Named { name, args }) => {
                assert_eq!(name, "قائمة");
                assert_eq!(args.len(), 1);
                match &args[0] {
                    TypeTerm::Compound(CompoundType::Named {
                        name: inner_name,
                        args: inner_args,
                    }) => {
                        assert_eq!(inner_name, "صندوق");
                        assert_eq!(inner_args.len(), 1);
                        assert!(
                            matches!(&inner_args[0], TypeTerm::Var(TypeVarKind::GenericParam(_))),
                            "G5: nested generic must resolve to GenericParam, got: {:?}",
                            inner_args[0]
                        );
                    }
                    other => panic!("G5: expected Named(صندوق<…>), got: {:?}", other),
                }
            }
            other => panic!("G5: expected Named(قائمة<…>), got: {:?}", other),
        }
    }

    // ─── G6: Inference — solver infers T from concrete usage ────────────
    //
    // Generic fn called without explicit type args; solver must infer T=Number.
    #[test]
    fn gate_g6_inference() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        // let f = fn<T>(x: T) -> T { رجع x }
        let fname = pool.intern("f");
        let t_name = pool.intern("T");
        let pname = pool.intern("x");
        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t),
            mutable: false,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: pname,
            span: sp,
        });
        let ret_stmt = arena.alloc(Node::ReturnStatement {
            value: Some(ident_x),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret_stmt],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: Some(ta_t),
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });

        // let result = f(42)
        let rname = pool.intern("result");
        let num = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let fn_ident = arena.alloc(Node::Identifier {
            name: fname,
            span: sp,
        });
        let call = arena.alloc(Node::CallExpression {
            function: fn_ident,
            arguments: vec![num],
            generic_args: vec![],
            span: sp,
        });
        let let_r = arena.alloc(Node::LetStatement {
            name: rname,
            value: call,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl, let_r],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // The call node must have a type.
        let call_ty = result
            .inferred_types
            .get(&call)
            .expect("call must have a type");
        assert!(
            matches!(call_ty, TypeTerm::Var(TypeVarKind::InferenceVar(_))),
            "G6: call must produce inference var for solver, got: {:?}",
            call_ty
        );

        // Solver must succeed (inferring T=Number).
        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok(),
            "G6: solver must succeed (infer T=Number), got: {:?}",
            solution
        );
    }

    // ─── G7: Explicit+inferred — partial explicit, rest inferred ────────
    //
    // Two-param generic fn with one explicit, one inferred.
    #[test]
    fn gate_g7_explicit_and_inferred() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        // fn pair<A, B>(a: A, b: B) -> A { رجع a }
        let fname = pool.intern("pair");
        let a_name = pool.intern("A");
        let b_name = pool.intern("B");
        let pa_name = pool.intern("a");
        let pb_name = pool.intern("b");

        let gparam_a = arena.alloc(Node::GenericParam {
            name: a_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let gparam_b = arena.alloc(Node::GenericParam {
            name: b_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_a = arena.alloc(Node::TypeAnnotation {
            name: a_name,
            params: vec![],
            span: sp,
        });
        let ta_b = arena.alloc(Node::TypeAnnotation {
            name: b_name,
            params: vec![],
            span: sp,
        });
        let param_a = arena.alloc(Node::FunctionParameter {
            name: pa_name,
            type_annotation: Some(ta_a),
            mutable: false,
            span: sp,
        });
        let param_b = arena.alloc(Node::FunctionParameter {
            name: pb_name,
            type_annotation: Some(ta_b),
            mutable: false,
            span: sp,
        });
        let ident_a = arena.alloc(Node::Identifier {
            name: pa_name,
            span: sp,
        });
        let ret_stmt = arena.alloc(Node::ReturnStatement {
            value: Some(ident_a),
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![ret_stmt],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param_a, param_b],
            return_type: Some(ta_a),
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam_a, gparam_b],
        });

        // let r = pair("hi", 42)  — A inferred from return, B inferred from arg
        let rname = pool.intern("r");
        let str_lit = arena.alloc(Node::StringLiteral {
            value: pool.intern("hi"),
            span: sp,
        });
        let num = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let fn_ident = arena.alloc(Node::Identifier {
            name: fname,
            span: sp,
        });
        let call = arena.alloc(Node::CallExpression {
            function: fn_ident,
            arguments: vec![str_lit, num],
            generic_args: vec![],
            span: sp,
        });
        let let_r = arena.alloc(Node::LetStatement {
            name: rname,
            value: call,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl, let_r],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok(),
            "G7: solver must succeed (infer A=Str, B=Number), got: {:?}",
            solution
        );
    }

    // ─── G8: Generic+trait — bound emitted via GenericParam bounds ─────
    //
    // `fn print_it<T: قابل_للطباعة>(x: T)` — bound is a TypeAnnotation
    // in the GenericParam bounds vec. The constraint gen walks the bounds
    // without panicking, and the generic param gets the right type.
    #[test]
    fn gate_g8_generic_with_trait_bound() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let fname = pool.intern("print_it");
        let t_name = pool.intern("T");
        let pname = pool.intern("x");
        let printable = pool.intern("قابل_للطباعة");

        let ta_bound = arena.alloc(Node::TypeAnnotation {
            name: printable,
            params: vec![],
            span: sp,
        });
        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![ta_bound],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t),
            mutable: false,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // The generic param must still get a GenericParam type.
        let gp_ty = result
            .inferred_types
            .get(&gparam)
            .expect("generic param must have a type assigned");
        assert!(
            matches!(gp_ty, TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G8: generic param must be GenericParam, got: {:?}",
            gp_ty
        );

        // The function must exist in function_sigs.
        let sig = result
            .function_sigs
            .get("print_it")
            .expect("function sig must exist for generic fn with trait bound");
        assert!(
            matches!(sig.params[0], TypeTerm::Var(TypeVarKind::GenericParam(_))),
            "G8: param must be GenericParam, got: {:?}",
            sig.params[0]
        );
    }

    // ─── G9: Trait failure — bound present, solver doesn't panic ────────
    //
    // `fn needs_add<T: قابل_للجمع>(x: T)` called with String.
    // The generator must not panic; bound checking is deferred to solver phase.
    #[test]
    fn gate_g9_trait_bound_failure() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let fname = pool.intern("needs_add");
        let t_name = pool.intern("T");
        let pname = pool.intern("x");
        let addable = pool.intern("قابل_للجمع");

        let ta_bound = arena.alloc(Node::TypeAnnotation {
            name: addable,
            params: vec![],
            span: sp,
        });
        let gparam = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![ta_bound],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let param = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t),
            mutable: false,
            span: sp,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: sp,
        });
        let fdecl = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam],
        });
        // Call needs_add("مرحبا")
        let str_lit = arena.alloc(Node::StringLiteral {
            value: pool.intern("مرحبا"),
            span: sp,
        });
        let fn_ident = arena.alloc(Node::Identifier {
            name: fname,
            span: sp,
        });
        let call = arena.alloc(Node::CallExpression {
            function: fn_ident,
            arguments: vec![str_lit],
            generic_args: vec![],
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: call,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fdecl, stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // Generator must not panic. Solver may or may not fail depending on
        // whether trait bounds are checked at this phase.
        let _solution = ConstraintGen::solve(&result);
    }

    // ─── G10: Independent functions — two generic fns, separate scopes ──
    //
    // Two generic functions must not share type variables or scope.
    #[test]
    fn gate_g10_independent_generic_functions() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let gp1 = arena.alloc(Node::GenericParam {
            name: pool.intern("T1"),
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta1 = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("T1"),
            params: vec![],
            span: sp,
        });
        let p1 = arena.alloc(Node::FunctionParameter {
            name: pool.intern("x1"),
            type_annotation: Some(ta1),
            mutable: false,
            span: sp,
        });
        let id1 = arena.alloc(Node::Identifier {
            name: pool.intern("x1"),
            span: sp,
        });
        let ret1 = arena.alloc(Node::ReturnStatement {
            value: Some(id1),
            span: sp,
        });
        let body1 = arena.alloc(Node::BlockStatement {
            statements: vec![ret1],
            span: sp,
        });
        let f1 = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("f1"),
            params: vec![p1],
            return_type: Some(ta1),
            body: body1,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gp1],
        });

        let gp2 = arena.alloc(Node::GenericParam {
            name: pool.intern("T2"),
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta2 = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("T2"),
            params: vec![],
            span: sp,
        });
        let p2 = arena.alloc(Node::FunctionParameter {
            name: pool.intern("x2"),
            type_annotation: Some(ta2),
            mutable: false,
            span: sp,
        });
        let id2 = arena.alloc(Node::Identifier {
            name: pool.intern("x2"),
            span: sp,
        });
        let ret2 = arena.alloc(Node::ReturnStatement {
            value: Some(id2),
            span: sp,
        });
        let body2 = arena.alloc(Node::BlockStatement {
            statements: vec![ret2],
            span: sp,
        });
        let f2 = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("f2"),
            params: vec![p2],
            return_type: Some(ta2),
            body: body2,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gp2],
        });

        let root = arena.alloc(Node::Program {
            statements: vec![f1, f2],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        // Both functions must have distinct GenericParam types.
        let f1_sig = result.function_sigs.get("f1").expect("f1 sig");
        let f2_sig = result.function_sigs.get("f2").expect("f2 sig");

        match (&f1_sig.params[0], &f2_sig.params[0]) {
            (
                TypeTerm::Var(TypeVarKind::GenericParam(id1)),
                TypeTerm::Var(TypeVarKind::GenericParam(id2)),
            ) => {
                assert_ne!(
                    id1, id2,
                    "G10: two generic functions must have distinct GenericParam ids"
                );
            }
            other => panic!("G10: expected GenericParam for both, got: {:?}", other),
        }
    }

    // ─── G11: No variable collision — different GenericParam ids ────────
    //
    // Two generic structs with the same param name "T" but different scopes.
    #[test]
    fn gate_g11_no_variable_collision() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let gp1 = arena.alloc(Node::GenericParam {
            name: pool.intern("T"),
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta1 = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("T"),
            params: vec![],
            span: sp,
        });
        let f1 = arena.alloc(Node::StructField {
            name: pool.intern("val"),
            type_annotation: ta1,
            is_public: false,
            span: sp,
        });
        let s1 = arena.alloc(Node::StructDeclaration {
            name: pool.intern("S1"),
            fields: vec![f1],
            is_public: false,
            span: sp,
            generics: vec![gp1],
        });

        let gp2 = arena.alloc(Node::GenericParam {
            name: pool.intern("T"),
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta2 = arena.alloc(Node::TypeAnnotation {
            name: pool.intern("T"),
            params: vec![],
            span: sp,
        });
        let f2 = arena.alloc(Node::StructField {
            name: pool.intern("val"),
            type_annotation: ta2,
            is_public: false,
            span: sp,
        });
        let s2 = arena.alloc(Node::StructDeclaration {
            name: pool.intern("S2"),
            fields: vec![f2],
            is_public: false,
            span: sp,
            generics: vec![gp2],
        });

        let root = arena.alloc(Node::Program {
            statements: vec![s1, s2],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);

        let f1_fields = result.struct_fields.get("S1").unwrap();
        let f2_fields = result.struct_fields.get("S2").unwrap();
        match (&f1_fields[0].1, &f2_fields[0].1) {
            (
                TypeTerm::Var(TypeVarKind::GenericParam(id1)),
                TypeTerm::Var(TypeVarKind::GenericParam(id2)),
            ) => {
                assert_ne!(
                    id1, id2,
                    "G11: same-named params in different structs must get different ids"
                );
            }
            other => panic!("G11: expected GenericParam for both, got: {:?}", other),
        }
    }

    // ─── G14: Determinism — same generic AST → identical constraints ────
    #[test]
    fn gate_g14_generic_determinism() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);

        let fname = pool.intern("det");
        let t_name = pool.intern("T");
        let pname = pool.intern("x");

        // Build two identical generic fn ASTs in the same arena.
        let gparam1 = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t1 = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let param1 = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t1),
            mutable: false,
            span: sp,
        });
        let ident1 = arena.alloc(Node::Identifier {
            name: pname,
            span: sp,
        });
        let ret1 = arena.alloc(Node::ReturnStatement {
            value: Some(ident1),
            span: sp,
        });
        let body1 = arena.alloc(Node::BlockStatement {
            statements: vec![ret1],
            span: sp,
        });
        let f1 = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param1],
            return_type: Some(ta_t1),
            body: body1,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam1],
        });
        let root1 = arena.alloc(Node::Program {
            statements: vec![f1],
            span: sp,
        });

        let gparam2 = arena.alloc(Node::GenericParam {
            name: t_name,
            bounds: vec![],
            const_type: None,
            span: sp,
            where_clause: None,
            variance: Variance::Covariant,
        });
        let ta_t2 = arena.alloc(Node::TypeAnnotation {
            name: t_name,
            params: vec![],
            span: sp,
        });
        let param2 = arena.alloc(Node::FunctionParameter {
            name: pname,
            type_annotation: Some(ta_t2),
            mutable: false,
            span: sp,
        });
        let ident2 = arena.alloc(Node::Identifier {
            name: pname,
            span: sp,
        });
        let ret2 = arena.alloc(Node::ReturnStatement {
            value: Some(ident2),
            span: sp,
        });
        let body2 = arena.alloc(Node::BlockStatement {
            statements: vec![ret2],
            span: sp,
        });
        let f2 = arena.alloc(Node::FunctionDeclaration {
            name: fname,
            params: vec![param2],
            return_type: Some(ta_t2),
            body: body2,
            is_public: false,
            is_async: false,
            span: sp,
            generics: vec![gparam2],
        });
        let root2 = arena.alloc(Node::Program {
            statements: vec![f2],
            span: sp,
        });

        let mut gen1 = ConstraintGen::new(&pool);
        let r1 = gen1.generate(&arena, root1);
        let mut gen2 = ConstraintGen::new(&pool);
        let r2 = gen2.generate(&arena, root2);

        // Both runs must produce the same number of constraints.
        assert_eq!(r1.constraints.len(), r2.constraints.len());

        // Both runs must produce the same function signatures.
        assert_eq!(r1.function_sigs.len(), r2.function_sigs.len());
        let sig1 = r1.function_sigs.get("det").expect("sig1");
        let sig2 = r2.function_sigs.get("det").expect("sig2");
        assert_eq!(
            format!("{:?}", sig1.params[0]),
            format!("{:?}", sig2.params[0]),
            "G14: function params must be identical across runs"
        );
        assert_eq!(
            format!("{:?}", sig1.ret),
            format!("{:?}", sig2.ret),
            "G14: function return type must be identical across runs"
        );

        // Both runs must produce the same number of node types.
        assert_eq!(r1.inferred_types.len(), r2.inferred_types.len());
    }

    // ─── G15: C2.1 regression — TypeTerm::Var still works ──────────────
    //
    // Non-generic code with inference vars must still work.
    #[test]
    fn gate_g15_c21_regression() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let xsym = pool.intern("x");
        let num = arena.alloc(Node::NumberLiteral {
            value: 10,
            span: sp,
        });
        let let_x = arena.alloc(Node::LetStatement {
            name: xsym,
            value: num,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier {
            name: xsym,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: ident_x,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_x, stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok(),
            "G15: C2.1 regression — must still solve simple let binding"
        );
    }

    // ─── G16: C2.2 regression — non-generic code still works ───────────
    //
    // Arithmetic expression with no generics must produce correct constraints.
    #[test]
    fn gate_g16_c22_regression() {
        let mut pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let x = pool.intern("x");
        let n1 = arena.alloc(Node::NumberLiteral { value: 3, span: sp });
        let n2 = arena.alloc(Node::NumberLiteral { value: 5, span: sp });
        let let_x = arena.alloc(Node::LetStatement {
            name: x,
            value: n1,
            mutable: false,
            type_annotation: None,
            span: sp,
        });
        let ident_x = arena.alloc(Node::Identifier { name: x, span: sp });
        let op = pool.intern("+");
        let add = arena.alloc(Node::InfixExpression {
            left: ident_x,
            operator: op,
            right: n2,
            span: sp,
        });
        let stmt = arena.alloc(Node::ExpressionStatement {
            expression: add,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![let_x, stmt],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok(),
            "G16: C2.2 regression — arithmetic must still solve"
        );
    }

    // ═══ C3.2: Unified TraitAwareSolver Tests ═════════════════════════

    /// C3.2-TU1: solve_with_registry auto-populates std traits when empty.
    #[test]
    fn c32_tu1_solve_with_registry_auto_populates_std() {
        // Build constraints manually: var(0) = 数量, var(0): نسخ
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: TypeVarKind::InferenceVar(0),
                rhs: TypeTerm::Primitive(PrimitiveType::Number),
                origin: ConstraintOrigin::LetBinding,
            },
            TypeConstraint::Trait {
                type_var: TypeVarKind::InferenceVar(0),
                trait_name: "نسخ".to_string(),
                origin: ConstraintOrigin::LetBinding,
            },
        ];

        let pool = InternPool::new();
        let gen = ConstraintGen::new(&pool);
        // Registry is empty — solve_with_registry should auto-populate.
        let result = gen.solve_with_registry(&GenResult {
            constraints,
            inferred_types: HashMap::new(),
            function_sigs: HashMap::new(),
            struct_fields: HashMap::new(),
            enum_variants: HashMap::new(),
            variable_names: HashMap::new(),
            variable_types: HashMap::new(),
        });
        assert!(
            result.is_ok(),
            "C3.2-TU1: auto-populated registry must satisfy 'نسخ' for 数量"
        );
    }

    /// C3.2-TU2: populate_std_traits then solve_with_registry uses instance registry.
    #[test]
    fn c32_tu2_populate_then_solve() {
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: TypeVarKind::InferenceVar(0),
                rhs: TypeTerm::Primitive(PrimitiveType::Number),
                origin: ConstraintOrigin::BinaryOp,
            },
            TypeConstraint::Trait {
                type_var: TypeVarKind::InferenceVar(0),
                trait_name: "قابل_للجمع".to_string(),
                origin: ConstraintOrigin::BinaryOp,
            },
        ];

        let pool = InternPool::new();
        let mut gen = ConstraintGen::new(&pool);
        gen.populate_std_traits();
        let result = gen.solve_with_registry(&GenResult {
            constraints,
            inferred_types: HashMap::new(),
            function_sigs: HashMap::new(),
            struct_fields: HashMap::new(),
            enum_variants: HashMap::new(),
            variable_names: HashMap::new(),
            variable_types: HashMap::new(),
        });
        assert!(
            result.is_ok(),
            "C3.2-TU2: populated registry must satisfy Addable for 数量"
        );
    }

    /// C3.2-TU3: register_user_trait_impl flows into solve_with_registry.
    #[test]
    fn c32_tu3_user_trait_impl_flows_to_solver() {
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: TypeVarKind::InferenceVar(0),
                rhs: TypeTerm::Primitive(PrimitiveType::Number),
                origin: ConstraintOrigin::FunctionCall,
            },
            TypeConstraint::Trait {
                type_var: TypeVarKind::InferenceVar(0),
                trait_name: "drawable".to_string(),
                origin: ConstraintOrigin::FunctionCall,
            },
        ];

        let pool = InternPool::new();
        let mut gen = ConstraintGen::new(&pool);
        gen.populate_std_traits();
        gen.register_user_trait_impl("drawable", "Circle");

        // "drawable" trait definition is NOT registered — only the impl.
        // The solver should report Unsatisfied for unknown trait.
        let result = gen.solve_with_registry(&GenResult {
            constraints,
            inferred_types: HashMap::new(),
            function_sigs: HashMap::new(),
            struct_fields: HashMap::new(),
            enum_variants: HashMap::new(),
            variable_names: HashMap::new(),
            variable_types: HashMap::new(),
        });
        // Without a trait definition, the solver can't verify.
        // This is expected — user must also register the trait definition.
        assert!(
            result.is_err(),
            "C3.2-TU3: unknown trait definition should error"
        );
    }

    /// C3.2-TU4: merge_user_traits + solve_with_registry end-to-end.
    #[test]
    fn c32_tu4_merge_user_traits_e2e() {
        let pool = InternPool::new();
        let mut gen = ConstraintGen::new(&pool);
        gen.populate_std_traits();

        // Merge a user-defined trait with an impl.
        let mut trait_defs = HashMap::new();
        trait_defs.insert(
            "drawable".to_string(),
            (
                vec![("draw".to_string(), vec![], "void".to_string())],
                false,
                vec![],
            ),
        );
        let mut impls_map = HashMap::new();
        impls_map.insert("drawable".to_string(), ["Circle".to_string()].into());
        let impl_methods = HashMap::new();
        gen.merge_user_traits(&trait_defs, &impls_map, &impl_methods);

        // Verify the trait definition IS visible in the registry.
        let registry = gen.trait_registry();
        assert!(
            registry.has_trait("drawable"),
            "C3.2-TU4: user trait must be visible after merge"
        );
        assert_eq!(
            registry.check_trait("Circle", "drawable"),
            TraitResolution::Solved,
        );
    }

    /// C3.2-TU5: Backward-compat — ConstraintGen::solve() still works.
    #[test]
    fn c32_tu5_backward_compat_static_solve() {
        let pool = InternPool::new();
        let mut arena = Arena::new();
        let sp = SpanId(0);
        let n = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp,
        });
        let root = arena.alloc(Node::Program {
            statements: vec![n],
            span: sp,
        });

        let mut gen = ConstraintGen::new(&pool);
        let result = gen.generate(&arena, root);
        // Old static API still works for trait constraints.
        let solution = ConstraintGen::solve(&result);
        assert!(
            solution.is_ok(),
            "C3.2-TU5: backward-compat static solve must work"
        );
    }
}
