//! Ownership analysis pass for the arena-based AST.
//!
//! Implements `ArenaVisitor` and runs after `SemanticArena::analyze()`.
//! Uses `OwnershipContext` (the adapter) — never touches `ownership.rs` directly.
//!
//! Scope-aware resolution: maintains its own scope stack during traversal
//! so shadowing is handled correctly without relying on SemanticArena's resolve.

use std::collections::{HashMap, HashSet};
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
    scope_stack: Vec<(usize, HashMap<SymbolId, NodeId>)>,
    /// ALL scopes ever created, keyed by scope_id.
    all_scopes: HashMap<usize, HashMap<SymbolId, NodeId>>,
    /// Currently active scope IDs.
    active_scopes: HashSet<usize>,
    /// Scope ID counter.
    next_scope_id: usize,
    /// Pre-computed mapping: SymbolId → human-readable string.
    symbol_strings: HashMap<SymbolId, String>,
    /// Variables that have had a field moved out (partial move tracking):
    /// variable symbol → set of moved field symbols.
    moved_fields: HashMap<SymbolId, HashSet<SymbolId>>,
    /// Reference holders: holder symbol → borrowed variable symbols.
    /// Populated when `متغير ب = &أ` / `ب = &أ` — used for NLL and dangling checks.
    ref_holders: HashMap<SymbolId, Vec<SymbolId>>,
}

impl OwnershipPass {
    pub fn new() -> Self {
        let mut pass = OwnershipPass {
            ctx: OwnershipContext::new(),
            type_id_map: HashMap::new(),
            type_props: TypePropertyMap::new(),
            scope_stack: Vec::new(),
            all_scopes: HashMap::new(),
            active_scopes: HashSet::new(),
            next_scope_id: 0,
            symbol_strings: HashMap::new(),
            moved_fields: HashMap::new(),
            ref_holders: HashMap::new(),
        };
        pass.enter_scope();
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
        self.all_scopes.clear();
        self.active_scopes.clear();
        self.next_scope_id = 0;
        self.symbol_strings = symbol_strings;
        self.moved_fields.clear();
        self.ref_holders.clear();
        self.enter_scope();
        self.visit_node(arena, root);
    }

    pub fn diagnostics(&self) -> &[OwnershipDiagnostic] {
        self.ctx.diagnostics()
    }

    pub fn valid(&self) -> bool {
        self.ctx.valid
    }

    // ── Scope management ───────────────────────────────────────────

    fn enter_scope(&mut self) -> usize {
        let scope_id = self.next_scope_id;
        self.next_scope_id += 1;
        let scope_map: HashMap<SymbolId, NodeId> = HashMap::new();
        self.scope_stack.push((scope_id, scope_map.clone()));
        self.all_scopes.insert(scope_id, scope_map);
        self.active_scopes.insert(scope_id);
        self.ctx.enter_scope();
        scope_id
    }

    fn exit_scope(&mut self) {
        if let Some((scope_id, _)) = self.scope_stack.pop() {
            self.active_scopes.remove(&scope_id);
        }
        self.ctx.exit_scope();
    }

    /// Declare a variable in the current (innermost) scope.
    fn scope_declare(&mut self, name: SymbolId, node: NodeId) {
        if let Some((_, scope)) = self.scope_stack.last_mut() {
            scope.insert(name, node);
        }
        if let Some((scope_id, _)) = self.scope_stack.last() {
            if let Some(scope_map) = self.all_scopes.get_mut(scope_id) {
                scope_map.insert(name, node);
            }
        }
    }

    /// Resolve a name by walking the scope stack from innermost outward.
    /// Returns the declaration NodeId and its scope ID.
    fn scope_resolve(&self, name: SymbolId) -> Option<(NodeId, usize)> {
        for (_, (scope_id, scope)) in self.scope_stack.iter().rev().enumerate() {
            if let Some(&node) = scope.get(&name) {
                return Some((node, *scope_id));
            }
        }
        // Search retired scopes for shadowing information
        for scope_id in (0..self.next_scope_id).rev() {
            if self.active_scopes.contains(&scope_id) {
                continue;
            }
            if let Some(scope) = self.all_scopes.get(&scope_id) {
                if let Some(&node) = scope.get(&name) {
                    return Some((node, scope_id));
                }
            }
        }
        None
    }

    /// Check if a scope is still active.
    fn is_scope_active(&self, scope_id: usize) -> bool {
        self.active_scopes.contains(&scope_id)
    }

    // ── Variable operations ────────────────────────────────────────

    fn use_variable(&mut self, decl_node: Option<(NodeId, usize)>, use_node: NodeId) {
        if let Some((decl, scope_id)) = decl_node {
            let var_name = self.ctx.lookup_variable(decl)
                .and_then(|vid| self.ctx.variables().get(vid))
                .map(|info| info.name.clone())
                .unwrap_or_else(|| "unknown".to_string());
            if !self.is_scope_active(scope_id) {
                self.ctx.error(
                    format!("المتغير '{}' مُستخدم خارج نطاقه (scope {})", var_name, scope_id),
                    Some(use_node),
                );
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.check_use_variable(var_id, use_node);
                self.ctx.update_last_use(var_id);
            }
        }
    }

    fn move_variable(&mut self, decl_node: Option<(NodeId, usize)>, dest: usize, use_node: NodeId) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx.error(
                    format!("المتغير مُستخدم خارج نطاقه"),
                    Some(use_node),
                );
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.move_variable(var_id, dest, use_node);
            }
        }
    }

    fn borrow_shared_var(&mut self, decl_node: Option<(NodeId, usize)>, use_node: NodeId) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx.error(
                    format!("المتغير مُستخدم خارج نطاقه"),
                    Some(use_node),
                );
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx.borrow_shared(var_id, use_node);
            }
        }
    }

    fn borrow_mutable_var(&mut self, decl_node: Option<(NodeId, usize)>, use_node: NodeId) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx.error(
                    format!("المتغير مُستخدم خارج نطاقه"),
                    Some(use_node),
                );
                return;
            }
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

    /// Resolve identifier, then check if it can be mutated (assigned to).
    fn resolve_and_assign(&mut self, name: SymbolId, node: NodeId) {
        if let Some((decl, scope_id)) = self.scope_resolve(name) {
            if !self.is_scope_active(scope_id) {
                self.ctx.error(
                    format!("المتغير مُستخدم خارج نطاقه"),
                    Some(node),
                );
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                // Assignment to a moved variable re-initializes it (valid).
                if self.ctx.is_moved(var_id) {
                    self.ctx.reinitialize(var_id);
                    self.ctx.update_last_use(var_id);
                    return;
                }
                self.ctx.can_mutate_variable(var_id, node);
            }
        }
    }

    // Dangling check: if the dereferenced holder points to a dropped or
    // moved variable, this is a use of a dangling reference.
    fn check_dangling_use(&mut self, arena: &Arena<Node>, id: NodeId, target: NodeId) {
        if let Node::Identifier { name, .. } = arena.get(target) {
            if let Some(borrowed) = self.ref_holders.get(name).cloned() {
                for b in borrowed {
                    if let Some((decl, _)) = self.scope_resolve(b) {
                        if let Some(var_id) = self.ctx.lookup_variable(decl) {
                            if self.ctx.is_dropped(var_id) || self.ctx.is_moved(var_id) {
                                self.ctx.error(
                                    format!("مرجع متدلي: المتغير '{}' لم يعد موجوداً عند إلغاء الإشارة", self.sym_str(b)),
                                    Some(id),
                                );
                            }
                        }
                    }
                }
            }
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

        if let Node::Identifier { name: src_name, .. } = arena.get(value) {
            if let Some((src_decl, _)) = self.scope_resolve(*src_name) {
                if let Some(src_var_id) = self.ctx.lookup_variable(src_decl) {
                    if let Some(src_info) = self.ctx.variables().get(src_var_id) {
                        let src_is_copy = self.type_props.is_copy(src_info.type_id);
                        if !src_is_copy {
                            // Moving a partially-moved struct as a whole is an error.
                            if self.moved_fields.get(src_name).map_or(false, |s| !s.is_empty()) {
                                self.ctx.error(
                                    format!("لا يمكن نقل الهيكل '{}' بعد نقل حقل منه", self.sym_str(*src_name)),
                                    Some(value),
                                );
                            } else {
                                self.resolve_and_move(*src_name, 0xFFFF, value);
                            }
                        }
                    }
                }
            }
        } else if let Node::FieldAccess { object, field, .. } = arena.get(value) {
            // `متغير الاسم = م.اسم;` — partial move of a struct field.
            if let Node::Identifier { name, .. } = arena.get(*object) {
                if let Some((decl, _)) = self.scope_resolve(*name) {
                    if let Some(var_id) = self.ctx.lookup_variable(decl) {
                        if let Some(info) = self.ctx.variables().get(var_id) {
                            let is_copy = self.type_props.is_copy(info.type_id);
                            if !is_copy {
                                self.moved_fields.entry(*name).or_default().insert(*field);
                            }
                        }
                    }
                }
            }
        } else if let Node::ReferenceExpression { target, .. } = arena.get(value) {
            // `متغير ب = &أ` — record the holder→borrowed association.
            if let Node::Identifier { name: target_name, .. } = arena.get(*target) {
                self.ref_holders.entry(name).or_default().push(*target_name);
            }
        }

        ((), WalkControl::Continue)
    }

    // ── Identifier resolution ────────────────────────────────────

    fn visit_identifier(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId,
    ) -> ((), WalkControl) {
        self.resolve_and_use(name, id);
        // NLL: when a reference holder is used (dereferenced/passed), the
        // borrow of its target ends at this last use.
        if let Some(borrowed) = self.ref_holders.get(&name).cloned() {
            for b in borrowed {
                if let Some((decl, _)) = self.scope_resolve(b) {
                    if let Some(var_id) = self.ctx.lookup_variable(decl) {
                        self.ctx.end_borrows_at_last_use(var_id);
                    }
                }
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_expression_statement(
        &mut self, arena: &Arena<Node>, _id: NodeId, expression: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, expression);
        ((), WalkControl::Continue)
    }

    fn visit_infix_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, left: NodeId,
        operator: SymbolId, right: NodeId,
    ) -> ((), WalkControl) {
        let op_str = self.sym_str(operator);
        self.visit_node(arena, right);

        if op_str == "=" {
            // `ب = &أ` — record the holder→borrowed association for NLL/dangling.
            if let Node::ReferenceExpression { target, .. } = arena.get(right) {
                if let (Node::Identifier { name: holder, .. }, Node::Identifier { name: target_name, .. })
                    = (arena.get(left), arena.get(*target))
                {
                    self.ref_holders.entry(*holder).or_default().push(*target_name);
                }
            }
            if let Node::Identifier { name, .. } = arena.get(left) {
                self.resolve_and_assign(*name, left);
            }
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
        &mut self, arena: &Arena<Node>, id: NodeId, target: NodeId,
    ) -> ((), WalkControl) {
        self.check_dangling_use(arena, id, target);
        self.visit_node(arena, target);
        ((), WalkControl::Continue)
    }

    fn visit_prefix_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, operator: SymbolId, right: NodeId,
    ) -> ((), WalkControl) {
        // The parser produces `PrefixExpression("*", expr)` for `*ptr`
        // (not `DereferenceExpression`), so treat prefix `*` as a deref.
        if self.sym_str(operator) == "*" {
            self.check_dangling_use(arena, id, right);
        }
        self.visit_node(arena, right);
        ((), WalkControl::Continue)
    }

    // ── Field access ─────────────────────────────────────────────

    fn visit_field_access(
        &mut self, arena: &Arena<Node>, id: NodeId, object: NodeId, field: SymbolId,
    ) -> ((), WalkControl) {
        // Using a field that was moved out of the struct is an error.
        if let Node::Identifier { name, .. } = arena.get(object) {
            if let Some(moved) = self.moved_fields.get(name) {
                if moved.contains(&field) {
                    self.ctx.error(
                        format!("الحقل '{}' منقول ولا يمكن استخدامه", self.sym_str(field)),
                        Some(id),
                    );
                }
            }
        }
        self.visit_node(arena, object);
        ((), WalkControl::Continue)
    }

    // ── Call expression ─────────────────────────────────────────

    fn visit_call_expression(
        &mut self, arena: &Arena<Node>, _id: NodeId, function: NodeId,
        arguments: &[NodeId], generic_args: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, function);
        for &a in arguments {
            self.visit_node(arena, a);
            // By-value argument of a non-copy type is moved into the call.
            if let Node::Identifier { name, .. } = arena.get(a) {
                if let Some((decl, _)) = self.scope_resolve(*name) {
                    if let Some(var_id) = self.ctx.lookup_variable(decl) {
                        if let Some(info) = self.ctx.variables().get(var_id) {
                            if !self.type_props.is_copy(info.type_id) {
                                if self.moved_fields.get(name).map_or(false, |s| !s.is_empty()) {
                                    self.ctx.error(
                                        format!("لا يمكن نقل الهيكل '{}' بعد نقل حقل منه", self.sym_str(*name)),
                                        Some(a),
                                    );
                                } else {
                                    self.resolve_and_move(*name, 0xFFFF, a);
                                }
                            }
                        }
                    }
                }
            }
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
