//! Ownership analysis pass for the arena-based AST.
//!
//! Implements `ArenaVisitor` and runs after `SemanticArena::analyze()`.
//! Uses `OwnershipContext` (the adapter) — never touches `ownership.rs` directly.
//!
//! Scope-aware resolution: maintains its own scope stack during traversal
//! so shadowing is handled correctly without relying on SemanticArena's resolve.

use std::collections::HashMap;
use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{Node, ConditionalBranch, ConditionalBranchKind, LoopKind};
use crate::intern::{Arena, NodeId, SpanId, SymbolId};
use crate::ownership_context::{OwnershipContext, OwnershipDiagnostic};
use crate::type_properties::{TypeProperties, TypePropertyMap};

/// The ownership analysis pass.
pub struct OwnershipPass {
    pub ctx: OwnershipContext,
    /// NodeId → type_id (usize index into TypePropertyMap).
    type_id_map: HashMap<NodeId, usize>,
    /// A2.3: Type properties from SemanticArena (single source of truth).
    type_props: TypePropertyMap,
    /// Per-scope declaration maps for name resolution (handles shadowing).
    scope_stack: Vec<HashMap<SymbolId, NodeId>>,
    /// Pre-computed mapping: SymbolId → human-readable string.
    symbol_strings: HashMap<SymbolId, String>,
}

impl OwnershipPass {
    pub fn new() -> Self {
        let mut pass = OwnershipPass {
            ctx: OwnershipContext::new(),
            type_id_map: HashMap::new(),
            type_props: TypePropertyMap::new(),
            scope_stack: Vec::new(),
            symbol_strings: HashMap::new(),
        };
        // Global scope
        pass.scope_stack.push(HashMap::new());
        pass
    }

    pub fn set_node_type_ids(&mut self, ids: HashMap<NodeId, usize>) {
        self.type_id_map = ids;
    }

    /// A2.3: Set type properties from SemanticArena (single source of truth).
    pub fn set_type_props(&mut self, props: TypePropertyMap) {
        self.type_props = props;
    }

    /// A2.3: Look up TypeProperties for a NodeId.
    #[allow(dead_code)]
    fn props_for_node(&self, node: NodeId) -> TypeProperties {
        let type_id = self.type_id_for(node);
        self.type_props.get(type_id)
    }

    fn type_id_for(&self, node: NodeId) -> usize {
        self.type_id_map.get(&node).copied().unwrap_or(0)
    }

    fn sym_str(&self, sym: SymbolId) -> String {
        self.symbol_strings.get(&sym).cloned().unwrap_or_else(|| format!("sym_{}", sym.0))
    }

    pub fn run(
        &mut self,
        arena: &Arena<Node>,
        root: NodeId,
        symbol_strings: HashMap<SymbolId, String>,
    ) {
        self.scope_stack.clear();
        self.scope_stack.push(HashMap::new());
        self.symbol_strings = symbol_strings;
        self.visit_node(arena, root);
    }

    pub fn diagnostics(&self) -> &[OwnershipDiagnostic] {
        self.ctx.diagnostics()
    }

    pub fn valid(&self) -> bool {
        self.ctx.valid
    }

    // ── Scope management ───────────────────────────────────────────

    fn enter_scope(&mut self) {
        self.scope_stack.push(HashMap::new());
        self.ctx.enter_scope();
    }

    fn exit_scope(&mut self) {
        self.scope_stack.pop();
        self.ctx.exit_scope();
    }

    /// Declare a variable in the current (innermost) scope.
    fn scope_declare(&mut self, name: SymbolId, node: NodeId) {
        if let Some(scope) = self.scope_stack.last_mut() {
            scope.insert(name, node);
        }
    }

    /// Resolve a name by walking the scope stack from innermost outward.
    fn scope_resolve(&self, name: SymbolId) -> Option<NodeId> {
        for scope in self.scope_stack.iter().rev() {
            if let Some(&node) = scope.get(&name) {
                return Some(node);
            }
        }
        None
    }

    // ── Variable operations ────────────────────────────────────────

    fn use_variable(&mut self, decl_node: Option<NodeId>, use_node: NodeId) {
        if let Some(decl) = decl_node {
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.check_use_variable(var_id, use_node);
                self.ctx.update_last_use(var_id);
            }
        }
    }

    fn move_variable(&mut self, decl_node: Option<NodeId>, dest: usize, use_node: NodeId) {
        if let Some(decl) = decl_node {
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.move_variable(var_id, dest, use_node);
            }
        }
    }

    fn borrow_shared_var(&mut self, decl_node: Option<NodeId>, use_node: NodeId) {
        if let Some(decl) = decl_node {
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.borrow_shared(var_id, use_node);
            }
        }
    }

    fn borrow_mutable_var(&mut self, decl_node: Option<NodeId>, use_node: NodeId) {
        if let Some(decl) = decl_node {
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.borrow_mutable(var_id, use_node);
            }
        }
    }

    /// Resolve identifier, then use the variable.
    fn resolve_and_use(&mut self, name: SymbolId, node: NodeId) {
        let decl = self.scope_resolve(name);
        self.use_variable(decl, node);
    }

    /// Resolve identifier, then move the variable.
    fn resolve_and_move(&mut self, name: SymbolId, dest: usize, node: NodeId) {
        let decl = self.scope_resolve(name);
        self.move_variable(decl, dest, node);
    }

    /// Resolve identifier, then borrow.
    fn resolve_and_borrow(&mut self, name: SymbolId, node: NodeId, mutable: bool) {
        let decl = self.scope_resolve(name);
        if mutable {
            self.borrow_mutable_var(decl, node);
        } else {
            self.borrow_shared_var(decl, node);
        }
    }
}

impl Default for OwnershipPass {
    fn default() -> Self {
        Self::new()
    }
}

impl ArenaVisitor for OwnershipPass {
    type Output = ();

    // ── Scoping nodes ──────────────────────────────────────────────

    fn visit_block_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.enter_scope();
        for &s in statements { self.visit_node(arena, s); }
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_function_declaration(
        &mut self, arena: &Arena<Node>, _id: NodeId, _name: SymbolId,
        params: &[NodeId], _return_type: Option<NodeId>, body: NodeId,
        _is_public: bool, _is_async: bool, _generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.enter_scope();
        for &p in params { self.visit_node(arena, p); }
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, condition: NodeId,
        consequence: NodeId, alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        self.enter_scope();
        self.visit_node(arena, consequence);
        self.exit_scope();
        if let Some(a) = alternative {
            self.enter_scope();
            self.visit_node(arena, a);
            self.exit_scope();
        }
        ((), WalkControl::Continue)
    }

    fn visit_while_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, condition: NodeId, body: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        self.enter_scope();
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_for_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, variable: NodeId,
        iterable: NodeId, end: NodeId, body: NodeId,
    ) -> ((), WalkControl) {
        self.enter_scope();
        self.visit_node(arena, variable);
        self.visit_node(arena, iterable);
        self.visit_node(arena, end);
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, condition: NodeId,
        consequence: NodeId, alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        self.enter_scope();
        self.visit_node(arena, consequence);
        self.exit_scope();
        if let Some(a) = alternative {
            self.enter_scope();
            self.visit_node(arena, a);
            self.exit_scope();
        }
        ((), WalkControl::Continue)
    }

    fn visit_match_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, value: NodeId, arms: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        for &a in arms { self.visit_node(arena, a); }
        ((), WalkControl::Continue)
    }

    fn visit_match_arm(
        &mut self, arena: &Arena<Node>, _id: NodeId, pattern: NodeId,
        _guard: Option<NodeId>, body: NodeId,
    ) -> ((), WalkControl) {
        self.enter_scope();
        self.visit_node(arena, pattern);
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_conditional_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId,
        discriminant: Option<NodeId>, branches: &[ConditionalBranch],
        default: Option<NodeId>,
    ) -> ((), WalkControl) {
        if let Some(d) = discriminant { self.visit_node(arena, d); }
        for branch in branches {
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => { self.visit_node(arena, *c); },
                ConditionalBranchKind::IfLet(_, v) => { self.visit_node(arena, *v); },
                ConditionalBranchKind::Pattern(p) => { self.visit_node(arena, *p); },
                ConditionalBranchKind::SwitchValue(v) => { self.visit_node(arena, *v); },
                ConditionalBranchKind::Default => {},
            }
            self.enter_scope();
            self.visit_node(arena, branch.consequence);
            self.exit_scope();
        }
        if let Some(d) = default {
            self.enter_scope();
            self.visit_node(arena, d);
            self.exit_scope();
        }
        ((), WalkControl::Continue)
    }

    fn visit_loop_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, kind: LoopKind, body: NodeId,
    ) -> ((), WalkControl) {
        match kind {
            LoopKind::While(c) => { self.visit_node(arena, c); },
            LoopKind::Repeat(c) => { self.visit_node(arena, c); },
            LoopKind::For(v, i) => {
                self.visit_node(arena, v);
                self.visit_node(arena, i);
            },
            LoopKind::Loop => {},
        }
        self.enter_scope();
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self, arena: &Arena<Node>, _id: NodeId, params: &[NodeId],
        body: NodeId, _return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.enter_scope();
        for &p in params { self.visit_node(arena, p); }
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    // ── Declarations ──────────────────────────────────────────────

    fn visit_function_parameter(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId,
        _type_annotation: Option<NodeId>, mutable: bool,
    ) -> ((), WalkControl) {
        let name_str = self.sym_str(name);
        let type_id = self.type_id_for(id);
        let props = self.type_props.get(type_id);
        self.ctx.declare_variable(name, id, type_id, self.scope_stack.len(), SpanId(0xFFFF), mutable, &name_str, props);
        self.scope_declare(name, id);
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        value: NodeId, mutable: bool,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let type_id = self.type_id_for(value);
        let name_str = self.sym_str(name);
        let props = self.type_props.get(type_id);
        self.ctx.declare_variable(name, id, type_id, self.scope_stack.len(), SpanId(0xFFFF), mutable, &name_str, props);
        self.scope_declare(name, id);
        ((), WalkControl::Continue)
    }

    // ── Identifier resolution ────────────────────────────────────

    fn visit_identifier(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId,
    ) -> ((), WalkControl) {
        self.resolve_and_use(name, id);
        ((), WalkControl::Continue)
    }

    // ── Assignment ───────────────────────────────────────────────

    fn visit_infix_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, left: NodeId,
        operator: SymbolId, right: NodeId,
    ) -> ((), WalkControl) {
        let op_str = self.sym_str(operator);
        self.visit_node(arena, right);

        if op_str == "=" {
            self.visit_node(arena, left);
        } else {
            self.visit_node(arena, left);
        }
        ((), WalkControl::Continue)
    }

    // ── Borrowing ───────────────────────────────────────────────

    fn visit_reference_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, target: NodeId, mutable: bool,
    ) -> ((), WalkControl) {
        if let Node::Identifier { name, .. } = arena.get(target) {
            self.resolve_and_borrow(*name, target, mutable);
        }
        self.visit_node(arena, target);
        ((), WalkControl::Continue)
    }

    fn visit_dereference_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, target: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, target);
        ((), WalkControl::Continue)
    }

    // ── Call expression ─────────────────────────────────────────

    fn visit_call_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, function: NodeId,
        arguments: &[NodeId], generic_args: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, function);
        for &a in arguments {
            if let Node::Identifier { name, .. } = arena.get(a) {
                self.resolve_and_move(*name, 0xFFFF, a);
            }
            self.visit_node(arena, a);
        }
        for &ga in generic_args {
            self.visit_node(arena, ga);
        }
        ((), WalkControl::Continue)
    }

    // ── Return ──────────────────────────────────────────────────

    fn visit_return_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, value: Option<NodeId>,
    ) -> ((), WalkControl) {
        if let Some(v) = value {
            if let Node::Identifier { name, .. } = arena.get(v) {
                self.resolve_and_move(*name, 0xFFFF, v);
            }
            self.visit_node(arena, v);
        }
        ((), WalkControl::Continue)
    }

    // ── Default ─────────────────────────────────────────────────

    fn visit_default(&mut self, _arena: &Arena<Node>, _id: NodeId) -> ((), WalkControl) {
        ((), WalkControl::Continue)
    }
}
