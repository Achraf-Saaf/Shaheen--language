//! Ownership analysis pass for the arena-based AST.
//!
//! Implements `ArenaVisitor` and runs after `SemanticArena::analyze()`.
//! Uses `OwnershipContext` (the adapter) — never touches `ownership.rs` directly.
//!
//! Scope-aware resolution: maintains its own scope stack during traversal
//! so shadowing is handled correctly without relying on SemanticArena's resolve.

use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{get_node_span, ConditionalBranch, ConditionalBranchKind, LoopKind, Node};
use crate::intern::{Arena, NodeId, SpanId, SpanTable, SymbolId};
use crate::ownership::{
    AccessKind, BorrowKind, Location, OwnershipSnapshot, ParamOwnership, Place,
};
use crate::ownership_context::{OwnershipContext, OwnershipDiagnostic};
use crate::type_properties::TypePropertyMap;
use std::collections::{HashMap, HashSet};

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
    /// `FieldAccess` nodes whose read the backend deep-duplicates
    /// (`transfer_source::ValueReadReason::DuplicatedArrayField`). Such a read
    /// yields an independent owner, so it must not mark the field moved —
    /// otherwise the walk refuses a later read of a field that still owns its
    /// original array.
    deep_duplicated_field_reads: HashSet<NodeId>,
    /// Reference holders: holder symbol → borrowed variable symbols.
    /// Populated when `متغير ب = &أ` / `ب = &أ` — used for NLL and dangling checks.
    ref_holders: HashMap<SymbolId, Vec<SymbolId>>,
    /// R3-B.3: when true, `visit_identifier`/`visit_field_access` skip the
    /// read-access check. Set while walking a path's *object/prefix* so the
    /// access is accounted once, at the full-place level (`كائن` in `كائن.ب`
    /// is not itself a read).
    suppress_read_access: bool,
    /// B.4.1: real source spans (from the arena `SpanTable`) used to derive
    /// `Location` for NLL liveness. `None` → all locations are dummy (0, 0),
    /// which preserves the previous conservative behaviour.
    spans: Option<SpanTable>,
    /// R3-B.4: when true, `use_variable` skips `update_last_use`. Set while
    /// walking the TARGET of a borrow (`&س` / `&متحرك س`): borrowing a place is
    /// NOT a use of it, and recording one here would wrongly extend older
    /// borrows of the same place up to the reborrow site (breaking T16).
    suppress_last_use: bool,
    /// R5: scope IDs of enclosing function declarations (innermost last).
    /// Used to reject returning a reference to a variable declared inside the
    /// function body (the reference would escape the function's scope).
    function_scope_stack: Vec<usize>,
    /// P0-B: when visiting a ConditionalExpression's Pattern branches, this
    /// holds the discriminant's NodeId so that `visit_pattern_identifier`
    /// can declare the binding using the canonical path and so that the
    /// discriminant can be moved (consumed) by the match.
    current_pattern_discriminant: Option<NodeId>,
    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: callee → parameter ownership modes,
    /// supplied by `SemanticArena::ownership_signatures` (builtins from the
    /// shared registry, user functions/externs from their annotations).
    ///
    /// `None` means the axis was NOT wired. The pass then keeps its pre-axis
    /// behaviour (every non-Copy identifier argument is moved into the call),
    /// which is how the harnesses written before this axis ran. Production
    /// callers (`main.rs`, LSP lint) always wire it.
    ownership_signatures: Option<HashMap<SymbolId, Vec<ParamOwnership>>>,
    /// AO-LOOP-MOVE-01: one set per enclosing loop body, holding the locals whose
    /// "move" was recorded by the *pre-axis* call-argument guess or by a
    /// `ارجع`/return (which leaves the function, so it cannot repeat per
    /// iteration). ADR-OWNERSHIP-ARGUMENT-TRANSFER-01 classifies a by-value
    /// argument as a READ of caller memory, not a transfer, so those recorded
    /// moves are not transfers and must not trip the loop rule.
    loop_move_exemptions: Vec<HashSet<usize>>,
    /// AO-BRANCH-JOIN-02: how the region the walk is inside leaves the point
    /// after it — fall through, `ارجع`, `اكسر` or `اكمل`. Statements past a leaf
    /// are unreachable and the region's exit decides which ownership state is
    /// published where.
    flow: Flow,
    /// AO-BRANCH-JOIN-02: one frame per enclosing loop, holding the states that
    /// reach its two exit edges.
    loop_frames: Vec<LoopFrame>,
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
            deep_duplicated_field_reads: HashSet::new(),
            ref_holders: HashMap::new(),
            suppress_read_access: false,
            spans: None,
            suppress_last_use: false,
            function_scope_stack: Vec::new(),
            current_pattern_discriminant: None,
            ownership_signatures: None,
            loop_move_exemptions: Vec::new(),
            flow: Flow::Live,
            loop_frames: Vec::new(),
        };
        pass.enter_scope();
        pass
    }

    pub fn set_node_type_ids(&mut self, ids: HashMap<NodeId, usize>) {
        self.type_id_map = ids;
    }

    /// Node ids whose `FieldAccess` read is deep-duplicated by the backend
    /// (see `SemanticArena::deep_duplicated_field_read_nodes`). Unwired means
    /// empty, which keeps the pre-existing conservative behaviour.
    pub fn set_deep_duplicated_field_reads(&mut self, nodes: HashSet<NodeId>) {
        self.deep_duplicated_field_reads = nodes;
    }

    /// B.4.1: Provide the arena `SpanTable` so real source locations flow into
    /// the ownership engine (NLL liveness). Without it, dummy (0,0) locations
    /// are used and the analysis behaves as before.
    pub fn set_spans(&mut self, spans: SpanTable) {
        self.spans = Some(spans);
    }

    /// A2.3: Set type properties from SemanticArena (single source of truth).
    pub fn set_type_props(&mut self, props: TypePropertyMap) {
        self.type_props = props;
    }

    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: supply the call-ownership axis from
    /// `SemanticArena::ownership_signatures`. Once set, the pass no longer
    /// guesses: `Borrow` / `MutBorrow` parameters borrow the caller's place for
    /// the call's duration, `Move` and `Copy` leave it owned (a by-value
    /// argument is a read of caller memory — ADR-OWNERSHIP-ARGUMENT-TRANSFER-01).
    pub fn set_ownership_signatures(&mut self, signatures: HashMap<SymbolId, Vec<ParamOwnership>>) {
        self.ownership_signatures = Some(signatures);
    }

    fn type_id_for(&self, node: NodeId) -> usize {
        self.type_id_map.get(&node).copied().unwrap_or(0)
    }

    /// AO-ARENA-PROJECTED-COPY-FIELD-01: the type the semantic core gave this
    /// node, when it typed the node at all.
    ///
    /// This exists so a caller that must distinguish "known Copy" from "no
    /// evidence" never goes through `type_id_for`, whose `0` fallback is the
    /// Number TypeId — i.e. Copy. Treating an untyped node as Copy would
    /// silently drop a real move; the ownership rule is the opposite
    /// (fail-closed), so both callers of this helper turn `None` into "not
    /// Copy".
    fn typed_node(&self, node: NodeId) -> Option<usize> {
        self.type_id_map.get(&node).copied()
    }

    /// AO-ARENA-PROJECTED-COPY-FIELD-01: is the VALUE this `field` access
    /// names a Copy type?
    ///
    /// `type_prop_map.get()` answers "not Copy" for an unregistered TypeId, so
    /// an unknown field type stays a move (conservative), and a field the
    /// semantic core typed as a primitive/`نسخ_مباشر` aggregate is a copy.
    fn projected_value_is_copy(&self, field_access: NodeId) -> bool {
        self.typed_node(field_access)
            .map(|tid| self.type_props.is_copy(tid))
            .unwrap_or(false)
    }

    fn sym_str(&self, sym: SymbolId) -> String {
        self.symbol_strings
            .get(&sym)
            .cloned()
            .unwrap_or_else(|| format!("sym_{}", sym.0))
    }

    /// B.4.1: Resolve a node's real source location from the arena `SpanTable`.
    /// Falls back to `Location::dummy()` when no spans are configured.
    fn loc_for(&self, arena: &Arena<Node>, node: NodeId) -> Location {
        match self.spans {
            Some(ref table) => {
                let span_id = get_node_span(arena.get(node));
                let span = table.get(span_id);
                Location::new(span.start_line, span.start_column)
            }
            None => Location::dummy(),
        }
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
        self.function_scope_stack.clear();
        self.suppress_read_access = false;
        self.flow = Flow::Live;
        self.loop_frames.clear();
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

    /// AO-LOOP-MOVE-01 — open a loop body: start recording the moves that are
    /// not per-iteration transfers (see `loop_move_exemptions`).
    fn push_loop_body(&mut self) {
        self.loop_move_exemptions.push(HashSet::new());
    }

    /// AO-LOOP-MOVE-01 — close a loop body and hand the exemption set to the
    /// caller. Nested loops share upward: a recorded non-transfer inside an inner
    /// body is also inside every enclosing body.
    fn pop_loop_body(&mut self) -> HashSet<usize> {
        let exempt = self.loop_move_exemptions.pop().unwrap_or_default();
        if let Some(parent) = self.loop_move_exemptions.last_mut() {
            parent.extend(exempt.iter().copied());
        }
        exempt
    }

    /// Record that the innermost loop body (if any) moved `local` for a reason
    /// that does not repeat per iteration.
    fn record_non_transfer_move(&mut self, local: usize) {
        if let Some(top) = self.loop_move_exemptions.last_mut() {
            top.insert(local);
        }
    }

    /// AO-LOOP-MOVE-01 — a move of an outer value inside a loop body is a
    /// use-after-move on the next iteration.
    ///
    /// The walk visits a loop body exactly once, so the second iteration was
    /// never modelled and `دالة main() { متغير س = "نص"; طالما(..) { متغير ص = س } }`
    /// was silently accepted (measured:
    /// `sh_ownsec_01_adversarial::ownsec_10_move_in_loop_body_rejected`, ACCEPT_INVALID).
    /// This compares the ownership state at loop entry with the state the body
    /// leaves behind: every local that (a) was already an owner at loop entry and
    /// (b) the body moved is reported.
    ///
    /// Deliberately conservative, in the safe direction:
    ///  * a value re-initialized in the body before its move is NOT in the diff
    ///    (`reinitialize` clears the moved flag), so the ordinary
    ///    accumulate-in-a-loop pattern stays valid;
    ///  * a local declared inside the body owns a fresh value each iteration, so
    ///    the entry-owner test filters it out;
    ///  * an unconditional `اكسر` would let Rust accept the program, because the
    ///    back-edge becomes unreachable, so the state that `اكسر` leaves
    ///    behind is folded into `post` in the same way the back edge re-enters
    ///    with it (AO-BRANCH-JOIN-02). The rule keeps its conservatism for a
    ///    body whose exit reachability the join cannot prove, which is what
    ///    `tests/ownership_loop_move.rs` and `ownsec_10` pin.
    ///  * `exempt` removes the moves that do not repeat: a `ارجع` leaves the
    ///    function, and a pre-axis call-argument "move" is a read under
    ///    ADR-OWNERSHIP-ARGUMENT-TRANSFER-01.
    fn check_loop_body_moves(
        &mut self,
        entry: &OwnershipSnapshot,
        post: &OwnershipSnapshot,
        loop_node: NodeId,
        exempt: &HashSet<usize>,
    ) {
        let newly_moved: Vec<usize> = post
            .moved_variables
            .difference(&entry.moved_variables)
            .filter(|local| entry.owners.contains_key(*local) && !exempt.contains(*local))
            .copied()
            .collect();
        for local in newly_moved {
            let name = self
                .ctx
                .variables()
                .iter()
                .find(|(_, info)| info.local_id == local)
                .map(|(_, info)| info.name.clone())
                .unwrap_or_else(|| format!("الموضع {local}"));
            self.ctx.error(
                format!(
                    "نقل داخل جسم حلقة: قيمة المتغير '{name}' تُنقل في كل تكرار، فاستعماله في التكرار التالي استعمالٌ لقيمة منقولة (العقدة {})",
                    loop_node.0
                ),
                Some(loop_node),
            );
        }
    }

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
        // R6: a holder declared in a scope that SURVIVES must not reference a
        // variable declared in the scope about to be popped — the borrow target
        // dies while the holder lives, leaving a dangling reference.
        // (Cloned: `error` borrows `self` mutably while iterating.)
        if let Some(popping_id) = self.scope_stack.last().map(|&(id, _)| id) {
            for (holder, borrowed_list) in self.ref_holders.clone() {
                if let Some((_, holder_scope)) = self.scope_resolve(holder) {
                    if holder_scope == popping_id {
                        continue; // holder dies with this scope — no escape
                    }
                    // R6: only a holder in a scope that REMAINS active survives
                    // the pop. Holders declared in already-exited (retired)
                    // scopes are dead, so their borrows cannot dangle.
                    if !self.active_scopes.contains(&holder_scope) {
                        continue;
                    }
                    for b in borrowed_list {
                        if let Some((_, b_scope)) = self.scope_resolve(b) {
                            if b_scope == popping_id {
                                self.ctx.error(
                                    format!(
                                        "مرجع متدلي: المتغير '{}' في النطاق الخارجي يُشير إلى '{}' المعلن في نطاق داخلي يخرج الآن",
                                        self.sym_str(holder),
                                        self.sym_str(b),
                                    ),
                                    None,
                                );
                            }
                        }
                    }
                }
            }
        }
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

    fn use_variable(
        &mut self,
        arena: &Arena<Node>,
        decl_node: Option<(NodeId, usize)>,
        use_node: NodeId,
    ) {
        if let Some((decl, scope_id)) = decl_node {
            let var_name = self
                .ctx
                .lookup_variable(decl)
                .and_then(|vid| self.ctx.variables().get(vid))
                .map(|info| info.name.clone())
                .unwrap_or_else(|| "unknown".to_string());
            if !self.is_scope_active(scope_id) {
                eprintln!(
                    "[R4DBG] use of '{}' declared in scope {} while scope_stack={:?} active_scopes={:?}",
                    var_name, scope_id,
                    self.scope_stack.iter().map(|&(id, _)| id).collect::<Vec<_>>(),
                    self.active_scopes.iter().copied().collect::<Vec<_>>()
                );
                self.ctx.error(
                    format!(
                        "المتغير '{}' مُستخدم خارج نطاقه (scope {})",
                        var_name, scope_id
                    ),
                    Some(use_node),
                );
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                let loc = self.loc_for(arena, use_node);
                self.ctx.check_use_variable(var_id, use_node, loc);
                // R3-B.4: the target of a borrow is not a use (see
                // `suppress_last_use`).
                if !self.suppress_last_use {
                    self.ctx.update_last_use(var_id, loc);
                }
            }
        }
    }

    fn move_variable(
        &mut self,
        arena: &Arena<Node>,
        decl_node: Option<(NodeId, usize)>,
        dest: usize,
        use_node: NodeId,
    ) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx
                    .error(format!("المتغير مُستخدم خارج نطاقه"), Some(use_node));
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx
                    .move_variable(var_id, dest, use_node, self.loc_for(arena, use_node));
            }
        }
    }

    fn borrow_shared_var(
        &mut self,
        arena: &Arena<Node>,
        decl_node: Option<(NodeId, usize)>,
        use_node: NodeId,
    ) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx
                    .error(format!("المتغير مُستخدم خارج نطاقه"), Some(use_node));
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx
                    .borrow_shared(var_id, use_node, self.loc_for(arena, use_node));
            }
        }
    }

    fn borrow_mutable_var(
        &mut self,
        arena: &Arena<Node>,
        decl_node: Option<(NodeId, usize)>,
        use_node: NodeId,
    ) {
        if let Some((decl, scope_id)) = decl_node {
            if !self.is_scope_active(scope_id) {
                self.ctx
                    .error(format!("المتغير مُستخدم خارج نطاقه"), Some(use_node));
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                self.ctx
                    .borrow_mutable(var_id, use_node, self.loc_for(arena, use_node));
            }
        }
    }

    /// Resolve identifier, then use the variable.
    fn resolve_and_use(&mut self, arena: &Arena<Node>, name: SymbolId, node: NodeId) {
        let decl = self.scope_resolve(name);
        self.use_variable(arena, decl, node);
    }

    /// Resolve identifier, then move the variable.
    fn resolve_and_move(&mut self, arena: &Arena<Node>, name: SymbolId, dest: usize, node: NodeId) {
        let decl = self.scope_resolve(name);
        self.move_variable(arena, decl, dest, node);
    }

    /// Resolve identifier, then borrow.
    fn resolve_and_borrow(
        &mut self,
        arena: &Arena<Node>,
        name: SymbolId,
        node: NodeId,
        mutable: bool,
    ) {
        let decl = self.scope_resolve(name);
        if mutable {
            self.borrow_mutable_var(arena, decl, node);
        } else {
            self.borrow_shared_var(arena, decl, node);
        }
    }

    /// Resolve identifier, then check if it can be mutated (assigned to).
    fn resolve_and_assign(&mut self, arena: &Arena<Node>, name: SymbolId, node: NodeId) {
        if let Some((decl, scope_id)) = self.scope_resolve(name) {
            if !self.is_scope_active(scope_id) {
                self.ctx
                    .error(format!("المتغير مُستخدم خارج نطاقه"), Some(node));
                return;
            }
            if let Some(var_id) = self.ctx.lookup_variable(decl) {
                let loc = self.loc_for(arena, node);
                // Assignment to a moved variable re-initializes it (valid).
                if self.ctx.is_moved(var_id) {
                    self.ctx.reinitialize(var_id);
                    self.ctx.update_last_use(var_id, loc);
                    return;
                }
                self.ctx.can_mutate_variable(var_id, node, loc);
            }
        }
    }

    // ── Place lowering (R3-B.1) ─────────────────────────────────

    /// R3-B.3: read-access check on the full place of an expression node.
    /// Pure validation via `check_access` — emits an error if a live mutable
    /// borrow overlaps. Skipped for path prefixes (see `suppress_read_access`).
    fn access_read(&mut self, arena: &Arena<Node>, node: NodeId) {
        if self.suppress_read_access {
            return;
        }
        if let Some(place) = self.resolve_place_from_node(arena, node) {
            self.ctx
                .check_access(&place, AccessKind::Read, node, self.loc_for(arena, node));
        }
    }

    /// Resolve an AST expression node into an ownership `Place`.
    /// R3-B.1: guarantees `س` / `كائن` / `كائن.أ` / `كائن.ب` / `*ص` lower to
    /// `Place::Variable` / `Place::Field` / `Place::Deref` here in the pass,
    /// before borrow registration (R3-B.2) and access checking (R3-B.3).
    ///
    /// Returns `None` for nodes that cannot be lowered to a borrowable place
    /// (literals, calls, method calls, unknown identifiers, ...).
    fn resolve_place_from_node(&self, arena: &Arena<Node>, node: NodeId) -> Option<Place> {
        match arena.get(node) {
            Node::Identifier { name, .. } => {
                let (decl, _) = self.scope_resolve(*name)?;
                let var_id = self.ctx.lookup_variable(decl)?;
                let local_id = self.ctx.get_local_id(var_id)?;
                Some(Place::Variable(local_id))
            }
            Node::FieldAccess { object, field, .. } => {
                let receiver = self.resolve_place_from_node(arena, *object)?;
                Some(Place::Field {
                    receiver: Box::new(receiver),
                    field: self.sym_str(*field),
                })
            }
            Node::IndexExpression { left, index, .. } => {
                let receiver = self.resolve_place_from_node(arena, *left)?;
                match arena.get(*index) {
                    Node::NumberLiteral { value, .. } => Some(Place::ConstantIndex {
                        receiver: Box::new(receiver),
                        offset: u64::try_from(*value).ok()?,
                        min_length: 0,
                        from_end: false,
                    }),
                    Node::Identifier { name, .. } => {
                        let (decl, _) = self.scope_resolve(*name)?;
                        let var_id = self.ctx.lookup_variable(decl)?;
                        let idx_local = self.ctx.get_local_id(var_id)?;
                        Some(Place::Index {
                            receiver: Box::new(receiver),
                            index: idx_local,
                        })
                    }
                    _ => None,
                }
            }
            Node::DereferenceExpression { target, .. } => {
                let receiver = self.resolve_place_from_node(arena, *target)?;
                Some(Place::Deref {
                    receiver: Box::new(receiver),
                })
            }
            Node::PrefixExpression {
                operator, right, ..
            } => {
                // The parser produces `PrefixExpression("*", expr)` for `*ptr`.
                if self.sym_str(*operator) == "*" {
                    let receiver = self.resolve_place_from_node(arena, *right)?;
                    Some(Place::Deref {
                        receiver: Box::new(receiver),
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    // R6: collect the borrowed-variable symbols of any `&ت` expressions nested
    // inside `value` (struct literal fields, including nested literals). Lets
    // `متغير ح = بنية { حقل: &س }` register the same holder→borrowed relation
    // as a direct `متغير ب = &أ`, so escaping-scope dangling detection works.
    fn collect_ref_targets(&self, arena: &Arena<Node>, node: NodeId, out: &mut Vec<SymbolId>) {
        match arena.get(node) {
            Node::ReferenceExpression { target, .. } => {
                if let Node::Identifier { name, .. } = arena.get(*target) {
                    out.push(*name);
                }
            }
            Node::StructLiteral { fields, .. } => {
                for &f in fields {
                    if let Node::StructFieldValue { value, .. } = arena.get(f) {
                        self.collect_ref_targets(arena, *value, out);
                    }
                }
            }
            _ => {}
        }
    }

    // Dangling check: if the dereferenced holder points to a dropped or
    // moved variable, this is a use of a dangling reference.
    //
    // AO-ARENA-FIELD-STORE-REF-01 (#124) — the R3-B.4 "using a reference after
    // its borrow ended" arm was REMOVED from this use site, and here is the
    // measurement that forces it. With a holder, `nll_end_for` ends the borrow
    // at the holder's last use and `is_borrow_live_at` asks `location <= end`.
    // This function runs AT a use of the holder, so the holder's true last use
    // is at least this location: evaluated against a correct (retrospective)
    // end the predicate is `location <= max(last_use over the whole body) >=
    // location` — always true. The only way it can answer `false` is that this
    // walk is forward and `last_use` so far is behind: every second `(*م)` use
    // therefore reports a dead borrow. Measured on
    // `.temp/probe124/v_*.sha` (`متغير م = &mut ه;` then two statements), arena
    // verdict vs the legacy route:
    //
    // | spelling order          | arena today | legacy |
    // | ----------------------- | ----------- | ------ |
    // | `م.عمر` then `م.اسم`    | accept      | accept |
    // | `(*م).عمر` then `(*م).عمر` | **reject** [E-OWNERSHIP] استخدام مرجع 'م' بعد انتهاء استعارته (السطر 6، العمود 6) | accept |
    // | `(*م).عمر` then `م.عمر` | accept      | accept |
    // | `م.عمر` then `(*م).عمر` | **reject**  | accept |
    // | one `(*م).عمر` read     | accept      | accept |
    //
    // The witness cell is the 5th case vs the 2nd/4th: the same place written
    // two ways, and only the `*` spelling is punished — a fact about this walk,
    // not about the program. Region enforcement stays where it is location-aware
    // and evidence-backed: `check_access` (`E-BORROW-CONFLICT`) at the access
    // site, and the MIR NLL analyzer (`src/nll.rs:compute_borrow_ends_from_uses`)
    // which DOES see the whole function before fixing an end. What remains here
    // is the part that is decidable forward: the referent was dropped or moved
    // before this deref — a dangling reference.
    fn check_dangling_use(&mut self, arena: &Arena<Node>, id: NodeId, target: NodeId) {
        if let Node::Identifier { name, .. } = arena.get(target) {
            if let Some(borrowed) = self.ref_holders.get(name).cloned() {
                for b in borrowed {
                    if let Some((decl, _)) = self.scope_resolve(b) {
                        if let Some(var_id) = self.ctx.lookup_variable(decl) {
                            if self.ctx.is_dropped(var_id) || self.ctx.is_moved(var_id) {
                                self.ctx.error(
                                    format!(
                                        "مرجع متدلي: المتغير '{}' لم يعد موجوداً عند إلغاء الإشارة",
                                        self.sym_str(b)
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
}

impl Default for OwnershipPass {
    fn default() -> Self {
        Self::new()
    }
}

// ── Region flow + branch join (SH-UNIFICATION-01 / AO-BRANCH-JOIN-01/02) ──
//
// One join rule for every branch form and every loop form the pass can meet.
// Before AO-BRANCH-JOIN-01 only `visit_conditional_expression` restored the
// pre-branch state per arm, and no arm knew that a branch which leaves the
// function cannot contribute its end state to the code after the branch.
// Before AO-BRANCH-JOIN-02 the walk also had no notion of `اكسر`, `اكمل` or the
// back edge: it analysed a loop body straight through its exit leaf and
// published the body residue as the state after the loop, which invented an
// owner on the paths that never reach the tail and lost the tail on the paths
// that skip it.

/// How the region the pass is currently inside leaves the point after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    /// The region's tail is reachable.
    Live,
    /// The region left the function (`ارجع`).
    Return,
    /// The region left the innermost loop (`اكسر`).
    Break,
    /// The region jumped to the next iteration (`اكمل`).
    Continue,
}

/// The states that reach the two edges out of the innermost loop, split by how
/// they got there.
struct LoopFrame {
    /// `اكسر` paths: these reach the point after the loop.
    break_states: Vec<OwnershipSnapshot>,
    /// `اكمل` paths: these reach the loop head again.
    continue_states: Vec<OwnershipSnapshot>,
}

impl OwnershipPass {
    /// Is the point the walk is about to reach actually reachable?
    fn is_reachable(&self) -> bool {
        self.flow == Flow::Live
    }

    /// Enter a region, remembering how control arrived there so the region can
    /// hand its own exit back to whatever encloses it.
    fn begin_region(&mut self) -> Flow {
        let entry = self.flow;
        self.flow = Flow::Live;
        entry
    }

    /// Leave a region. A region that fell through goes back to how control
    /// arrived; a region that left keeps propagating, because the statements
    /// after it — in the arm, in the enclosing block, in the loop body — are
    /// unreachable through it. The leaf already published its state to the loop
    /// frame once, so leaving a region never publishes again.
    fn end_region(&mut self, entry: Flow) {
        if self.flow == Flow::Live {
            self.flow = entry;
        }
    }

    /// `اكسر`: capture the state, publish it to the enclosing loop, and refuse to
    /// walk the statements the leaf makes unreachable.
    fn handle_break(&mut self) {
        if self.is_reachable() {
            self.push_break_state();
            self.flow = Flow::Break;
        }
    }

    /// `اكمل`: the same, but the state re-enters the loop head instead of leaving.
    fn handle_continue(&mut self) {
        if self.is_reachable() {
            self.push_continue_state();
            self.flow = Flow::Continue;
        }
    }

    fn push_break_state(&mut self) {
        if let Some(frame) = self.loop_frames.last_mut() {
            frame.break_states.push(self.ctx.take_snapshot());
        }
    }

    fn push_continue_state(&mut self) {
        if let Some(frame) = self.loop_frames.last_mut() {
            frame.continue_states.push(self.ctx.take_snapshot());
        }
    }

    /// Open a loop region: the body runs with a fresh flow and its own frame.
    fn begin_loop(&mut self) -> Flow {
        let outer = self.begin_region();
        self.loop_frames.push(LoopFrame {
            break_states: Vec::new(),
            continue_states: Vec::new(),
        });
        outer
    }

    /// The shared shape of every loop form: the state at the loop head, the
    /// body as a region with its own frame, then the loop exit join.
    fn walk_loop_region(&mut self, arena: &Arena<Node>, loop_node: NodeId, body: NodeId) {
        let entry = self.ctx.take_snapshot();
        let outer = self.begin_loop();
        self.push_loop_body();
        self.enter_scope();
        self.visit_node(arena, body);
        self.exit_scope();
        let exempt = self.pop_loop_body();
        self.finish_loop(outer, &entry, loop_node, &exempt);
    }

    /// Close a loop region and publish the state after it.
    ///
    /// The state after a loop is the fixpoint at its exit: the entry state (the
    /// path that never iterated) joined with every state the body reached — its
    /// `اكسر` paths, its `اكمل` paths, and its tail when that tail is reachable.
    /// Folding the body-side states is the same rule that makes the back edge
    /// re-enter with them, so a value moved inside the body stays moved after the
    /// loop even though the zero-iteration path leaves it owned, while a value the
    /// body *re-initializes* before moving stays owned, because the union sees the
    /// fresh owner.
    ///
    /// `outer` is how control arrived at the loop: the leaf of a body cannot
    /// decide what happens after the loop, so `اكسر` / `اكمل` / a trailing `ارجع`
    /// all end there.
    fn finish_loop(
        &mut self,
        outer: Flow,
        entry: &OwnershipSnapshot,
        loop_node: NodeId,
        exempt: &HashSet<usize>,
    ) {
        let frame = self
            .loop_frames
            .pop()
            .expect("a loop frame is pushed with its body");
        let mut body_side: Vec<OwnershipSnapshot> = if self.is_reachable() {
            vec![self.ctx.take_snapshot()]
        } else {
            Vec::new()
        };
        body_side.extend(frame.break_states.into_iter());
        body_side.extend(frame.continue_states.into_iter());

        // AO-LOOP-MOVE-01: what the body leaves behind is what the next iteration
        // re-enters with, so a transfer of a value that already had an owner at
        // the loop head lands on a moved place.
        let post = self
            .union_snapshots(&body_side)
            .unwrap_or_else(|| entry.clone());
        self.check_loop_body_moves(entry, &post, loop_node, exempt);

        let mut at_exit = vec![entry.clone()];
        at_exit.extend(body_side.into_iter());
        let exit = self
            .union_snapshots(&at_exit)
            .unwrap_or_else(|| entry.clone());
        self.ctx.restore_snapshot(&exit);
        self.project_state_to_entry(entry);
        self.flow = outer;
    }

    /// Fold states into one, without disturbing the state the walk is in. The
    /// operations are a union for owners/moves/drops and an intersection for
    /// borrows; both are associative, so a pairwise fold is exact.
    fn union_snapshots(&mut self, states: &[OwnershipSnapshot]) -> Option<OwnershipSnapshot> {
        let mut acc = states.first()?.clone();
        if states.len() == 1 {
            return Some(acc);
        }
        let current = self.ctx.take_snapshot();
        self.ctx.restore_snapshot(&acc);
        for state in &states[1..] {
            self.ctx.merge_branch_states(&acc, state);
            acc = self.ctx.take_snapshot();
        }
        self.ctx.restore_snapshot(&current);
        Some(acc)
    }

    /// Locals are numbered once for the whole function, so a join that folds the
    /// back edge into the loop exit must not also publish the locals the body
    /// declared: they die with the region that declared them. Dropping them here
    /// keeps the behaviour the walk already had before loops were modelled (the
    /// state after a body-declared local goes dead with it) while retaining every
    /// state the loop head already knew.
    fn project_state_to_entry(&mut self, entry: &OwnershipSnapshot) {
        let known = |local: &usize| {
            entry.owners.contains_key(local)
                || entry.moved_variables.contains(local)
                || entry.dropped_variables.contains(local)
        };
        let mut cur = self.ctx.take_snapshot();
        cur.owners.retain(|local, _| known(local));
        cur.moved_variables.retain(known);
        cur.dropped_variables.retain(known);
        cur.is_borrowed.retain(|local, _| known(local));
        cur.var_to_borrows.retain(|local, _| known(local));
        cur.borrow_to_var.retain(|_, local| known(local));
        let borrow_owner = cur.borrow_to_var.clone();
        cur.active_borrows
            .retain(|b| borrow_owner.get(&b.borrow_id).map_or(false, known));
        self.ctx.restore_snapshot(&cur);
    }

    /// Merge the end states of the paths that can actually reach the point after
    /// a branch. A path that leaves the region is already absent from `states`.
    /// When no path falls through, the code after the branch is unreachable and
    /// the state is left exactly as it was on entry to the branch.
    fn join_fallthrough_states(
        &mut self,
        before: &OwnershipSnapshot,
        states: Vec<OwnershipSnapshot>,
    ) {
        match self.union_snapshots(&states) {
            Some(merged) => {
                self.ctx.restore_snapshot(&merged);
                self.flow = Flow::Live;
            }
            None => {
                // No arm fell through: the code after the branch is unreachable
                // through it. The exits the arms did have (`اكسر` / `اكمل`) were
                // already published at their own boundaries, so all that is left
                // is to stop the tail from being read — `Flow::Return` here means
                // "this region left", not literally `ارجع`.
                self.ctx.restore_snapshot(before);
                self.flow = Flow::Return;
            }
        }
    }

    /// Analyze one arm from the state that entered the branch, hand its exit to
    /// the enclosing region, and keep its end state only if the arm can fall
    /// through. This replaces the old syntactic `body_diverges` guess: an arm is
    /// diverging when the walk actually left it, whatever the leaf looked like.
    fn visit_branch_arm(
        &mut self,
        arena: &Arena<Node>,
        before: &OwnershipSnapshot,
        body: NodeId,
    ) -> Option<OwnershipSnapshot> {
        self.ctx.restore_snapshot(before);
        self.begin_region();
        self.enter_scope();
        self.visit_node(arena, body);
        self.exit_scope();
        self.close_arm_region()
    }

    /// Close one arm region: keep its end state only if the arm can fall
    /// through, and hand a `اكسر` / `اكمل` to the enclosing loop. The arm does not
    /// restore the enclosing arrival — each arm starts its own region, and the
    /// branch join decides what the code after the branch sees.
    fn close_arm_region(&mut self) -> Option<OwnershipSnapshot> {
        if self.is_reachable() {
            Some(self.ctx.take_snapshot())
        } else {
            None
        }
    }
}

impl ArenaVisitor for OwnershipPass {
    type Output = ();

    // ── Scoping nodes ──────────────────────────────────────────────

    fn visit_block_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.enter_scope();
        let entry_flow = self.begin_region();
        for &s in statements {
            self.visit_node(arena, s);
            // AO-BRANCH-JOIN-02: past a leaf (`ارجع` / `اكسر` / `اكمل`) the
            // remaining statements are unreachable, so they are not analysed and
            // their state is not published anywhere.
            if !self.is_reachable() {
                break;
            }
        }
        self.exit_scope();
        self.end_region(entry_flow);
        ((), WalkControl::Continue)
    }

    fn visit_function_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        _name: SymbolId,
        params: &[NodeId],
        _return_type: Option<NodeId>,
        body: NodeId,
        _is_public: bool,
        _is_async: bool,
        _generics: &[NodeId],
    ) -> ((), WalkControl) {
        let fn_scope = self.enter_scope();
        self.function_scope_stack.push(fn_scope);
        // AO-BRANCH-JOIN-02: a nested function is its own control-flow region —
        // its `اكسر` cannot reach an outer loop and its `ارجع` leaves itself.
        let caller_flow = std::mem::replace(&mut self.flow, Flow::Live);
        let caller_frames = std::mem::take(&mut self.loop_frames);
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.loop_frames = caller_frames;
        self.flow = caller_flow;
        self.function_scope_stack.pop();
        self.exit_scope();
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
        let before = self.ctx.take_snapshot();
        let mut states = Vec::new();
        if let Some(state) = self.visit_branch_arm(arena, &before, consequence) {
            states.push(state);
        }
        match alternative {
            Some(alt) => {
                if let Some(state) = self.visit_branch_arm(arena, &before, alt) {
                    states.push(state);
                }
            }
            // The branch may not have been taken at all, so the entry state is
            // itself a reachable end state.
            None => states.push(before.clone()),
        }
        self.join_fallthrough_states(&before, states);
        ((), WalkControl::Continue)
    }

    fn visit_while_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        self.walk_loop_region(arena, id, body);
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
        // `لكل` reaches this hook only as a nested node: the normalizer rewrites
        // it into a `LoopExpression` whose lowering carries the same children,
        // and that arm is the live one. Measured by
        // `shuni02_01_loop_surface_and_exit_leaves_are_measured`.
        self.enter_scope();
        self.visit_node(arena, variable);
        self.visit_node(arena, iterable);
        self.visit_node(arena, end);
        self.walk_loop_region(arena, id, body);
        self.exit_scope();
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
        self.enter_scope();
        if let Some(init) = init {
            self.visit_node(arena, init);
        }
        if let Some(cond) = condition {
            self.visit_node(arena, cond);
        }
        if let Some(upd) = update {
            self.visit_node(arena, upd);
        }
        self.walk_loop_region(arena, id, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_expression(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, condition);
        let before = self.ctx.take_snapshot();
        let mut states = Vec::new();
        if let Some(state) = self.visit_branch_arm(arena, &before, consequence) {
            states.push(state);
        }
        match alternative {
            Some(alt) => {
                if let Some(state) = self.visit_branch_arm(arena, &before, alt) {
                    states.push(state);
                }
            }
            None => states.push(before.clone()),
        }
        self.join_fallthrough_states(&before, states);
        ((), WalkControl::Continue)
    }

    fn visit_match_expression(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        value: NodeId,
        arms: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let before = self.ctx.take_snapshot();
        let mut states = Vec::new();
        for &arm in arms {
            self.ctx.restore_snapshot(&before);
            self.begin_region();
            self.visit_node(arena, arm);
            if let Some(state) = self.close_arm_region() {
                states.push(state);
            }
        }
        // No exhaustiveness is assumed here: the unmatched path keeps the entry
        // state, which is the conservative choice.
        states.push(before.clone());
        self.join_fallthrough_states(&before, states);
        ((), WalkControl::Continue)
    }

    fn visit_match_arm(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        pattern: NodeId,
        _guard: Option<NodeId>,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.enter_scope();
        self.visit_node(arena, pattern);
        self.visit_node(arena, body);
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    fn visit_conditional_expression(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        discriminant: Option<NodeId>,
        branches: &[ConditionalBranch],
        default: Option<NodeId>,
    ) -> ((), WalkControl) {
        if let Some(d) = discriminant {
            self.visit_node(arena, d);
        }

        if branches.is_empty() {
            if let Some(d) = default {
                self.enter_scope();
                self.visit_node(arena, d);
                self.exit_scope();
            }
            return ((), WalkControl::Continue);
        }

        // P0-B: detect whether this conditional has Pattern branches that
        // consume the discriminant. If the discriminant is non-Copy, the
        // match consumes it — we must move it in each Pattern branch.
        let has_pattern_branches = branches
            .iter()
            .any(|b| matches!(&b.kind, ConditionalBranchKind::Pattern(_)));
        let discriminant_is_non_copy = discriminant.map_or(false, |d| {
            let tid = self.type_id_for(d);
            !self.type_props.is_copy(tid)
        });
        let should_consume_discriminant = has_pattern_branches && discriminant_is_non_copy;

        // R7: path-sensitive branch analysis. Each branch is analyzed from the
        // SAME pre-branch state (moves along one path must not leak into the
        // other path's analysis), then the branch end-states are joined:
        // a variable moved along ANY path is treated as moved afterwards, and
        // a borrow must outlive EVERY path to survive. When no default branch
        // exists, the "not taken" path (the pre-state) is part of the join.
        let before_snap = self.ctx.take_snapshot();
        let mut branch_states: Vec<OwnershipSnapshot> = Vec::new();

        for branch in branches {
            self.ctx.restore_snapshot(&before_snap);
            self.begin_region();
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => {
                    self.visit_node(arena, *c);
                }
                ConditionalBranchKind::IfLet(_, v) => {
                    self.visit_node(arena, *v);
                }
                ConditionalBranchKind::Pattern(p) => {
                    // P0-B: set discriminant context so visit_pattern_identifier
                    // can declare bindings using the canonical path.
                    self.current_pattern_discriminant = discriminant;
                    self.visit_node(arena, *p);
                    self.current_pattern_discriminant = None;
                    // P0-B: consume the discriminant if non-Copy. The match
                    // destructures the scrutinee — this is a move, regardless
                    // of which arm is taken. Done per-branch (snapshot restore
                    // ensures each branch starts from the same pre-state, so
                    // the moves are independent and the join correctly merges
                    // them: moved ∪ moved = moved).
                    if should_consume_discriminant {
                        if let Some(d) = discriminant {
                            if let Node::Identifier { name, .. } = arena.get(d) {
                                self.resolve_and_move(arena, *name, 0xFFFF, d);
                            }
                        }
                    }
                }
                ConditionalBranchKind::SwitchValue(v) => {
                    self.visit_node(arena, *v);
                }
                ConditionalBranchKind::Default => {}
            }
            self.enter_scope();
            self.visit_node(arena, branch.consequence);
            self.exit_scope();
            // AO-BRANCH-JOIN-01: an arm that leaves the region has no
            // fall-through state to contribute. AO-BRANCH-JOIN-02: the exit is
            // handed to the enclosing region, so a leaf inside an arm reaches the
            // loop exit / the statements behind the branch instead of the tail.
            if let Some(state) = self.close_arm_region() {
                branch_states.push(state);
            }
        }

        if let Some(d) = default {
            self.ctx.restore_snapshot(&before_snap);
            self.begin_region();
            self.enter_scope();
            self.visit_node(arena, d);
            self.exit_scope();
            if let Some(state) = self.close_arm_region() {
                branch_states.push(state);
            }
        } else {
            // The conditional may not have been taken — the pre-state is also
            // a reachable end state.
            branch_states.push(before_snap.clone());
        }

        // Join the end states of the arms that can actually reach this point
        // (union for moves/drops, intersection for borrows — both set
        // operations are associative, so pairwise folding is exact).
        self.join_fallthrough_states(&before_snap, branch_states);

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
            LoopKind::While(c) => {
                self.visit_node(arena, c);
            }
            LoopKind::Repeat(c) => {
                self.visit_node(arena, c);
            }
            LoopKind::For(v, i) => {
                self.visit_node(arena, v);
                self.visit_node(arena, i);
            }
            LoopKind::Loop => {}
        }
        // Only the BODY is compared against loop entry: the guard/iterator are
        // visited above, and a move there is a move the linear walk already sees.
        self.walk_loop_region(arena, id, body);
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        params: &[NodeId],
        body: NodeId,
        _return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.enter_scope();
        let caller_flow = std::mem::replace(&mut self.flow, Flow::Live);
        let caller_frames = std::mem::take(&mut self.loop_frames);
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.loop_frames = caller_frames;
        self.flow = caller_flow;
        self.exit_scope();
        ((), WalkControl::Continue)
    }

    // ── Declarations ──────────────────────────────────────────────

    fn visit_function_parameter(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        _type_annotation: Option<NodeId>,
        mutable: bool,
    ) -> ((), WalkControl) {
        let name_str = self.sym_str(name);
        let type_id = self.type_id_for(id);
        let props = self.type_props.get(type_id);
        self.ctx.declare_variable(
            name,
            id,
            type_id,
            self.scope_stack.len(),
            SpanId(0xFFFF),
            mutable,
            &name_str,
            props,
        );
        self.scope_declare(name, id);
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
        mutable: bool,
        _type_annotation: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.visit_node(arena, value);
        let type_id = self.type_id_for(value);
        let name_str = self.sym_str(name);
        let props = self.type_props.get(type_id);
        self.ctx.declare_variable(
            name,
            id,
            type_id,
            self.scope_stack.len(),
            SpanId(0xFFFF),
            mutable,
            &name_str,
            props,
        );
        self.scope_declare(name, id);

        if let Node::Identifier { name: src_name, .. } = arena.get(value) {
            if let Some((src_decl, _)) = self.scope_resolve(*src_name) {
                if let Some(src_var_id) = self.ctx.lookup_variable(src_decl) {
                    if let Some(src_info) = self.ctx.variables().get(src_var_id) {
                        let src_is_copy = self.type_props.is_copy(src_info.type_id);
                        if !src_is_copy {
                            // Moving a partially-moved struct as a whole is an error.
                            if self
                                .moved_fields
                                .get(src_name)
                                .map_or(false, |s| !s.is_empty())
                            {
                                self.ctx.error(
                                    format!(
                                        "لا يمكن نقل الهيكل \"{}\" بعد نقل حقل منه",
                                        self.sym_str(*src_name)
                                    ),
                                    Some(value),
                                );
                            } else {
                                self.resolve_and_move(arena, *src_name, 0xFFFF, value);
                            }
                        }
                    }
                }
            }
        } else if let Node::FieldAccess { object, field, .. } = arena.get(value) {
            // `متغير الاسم = م.اسم;` — partial move of a struct field.
            //
            // AO-ARENA-PROJECTED-COPY-FIELD-01: a field whose OWN type is Copy
            // is copied out, not moved. The previous rule keyed the decision on
            // the struct's Copy-ness alone, so `متغير بداية = س.الموقع` (Number
            // field of a non-Copy struct) left the field marked moved; every
            // later read of it — and any whole use of `س` — was then refused.
            // That false reject stopped `compiler/combined.sha` before the
            // gate while the legacy route compiles the same shape. The field's
            // type comes from the FieldAccess node itself (`SemanticArena`
            // types it with the projected field's TypeId); absence of a type is
            // "not known Copy", never the TypeId-0 (Number) fallback.
            if let Node::Identifier { name, .. } = arena.get(*object) {
                if let Some((decl, _)) = self.scope_resolve(*name) {
                    if let Some(var_id) = self.ctx.lookup_variable(decl) {
                        if let Some(info) = self.ctx.variables().get(var_id) {
                            let struct_is_copy = self.type_props.is_copy(info.type_id);
                            let field_is_copy = self.projected_value_is_copy(value);
                            if !struct_is_copy
                                && !field_is_copy
                                && !self.deep_duplicated_field_reads.contains(&value)
                            {
                                self.moved_fields.entry(*name).or_default().insert(*field);
                            }
                        }
                    }
                }
            }
        } else if let Node::ReferenceExpression { target, .. } = arena.get(value) {
            // `متغير ب = &أ` — record the holder→borrowed association.
            if let Node::Identifier {
                name: target_name, ..
            } = arena.get(*target)
            {
                self.ref_holders.entry(name).or_default().push(*target_name);
            }
            // R3-B.4 (NLL): bind the borrow created while visiting `value` to
            // this variable so its end = max(last_use(أ), last_use(ب)).
            if let Some(holder_var_id) = self.ctx.lookup_variable(id) {
                self.ctx.bind_last_borrow_to_holder(holder_var_id);
            }
        } else {
            // R6: `متغير ح = بنية { حقل: &س }` — references stored inside a
            // struct literal create a holder relationship like a direct `&أ`.
            let mut targets = Vec::new();
            self.collect_ref_targets(arena, value, &mut targets);
            if !targets.is_empty() {
                let entry = self.ref_holders.entry(name).or_default();
                for t in targets {
                    entry.push(t);
                }
                if let Some(holder_var_id) = self.ctx.lookup_variable(id) {
                    self.ctx.bind_last_borrow_to_holder(holder_var_id);
                }
            }
        }

        ((), WalkControl::Continue)
    }

    // ── Identifier resolution ────────────────────────────────────

    fn visit_identifier(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> ((), WalkControl) {
        self.resolve_and_use(arena, name, id);

        // Partial-move whole-use detection: using a struct as a whole after
        // any field has been moved out is an error.  Skipped when the
        // identifier is a path prefix (suppress_read_access == true) because
        // field/index access is handled separately.
        if !self.suppress_read_access {
            if let Some(moved) = self.moved_fields.get(&name) {
                if !moved.is_empty() {
                    if let Some((decl, _)) = self.scope_resolve(name) {
                        if let Some(var_id) = self.ctx.lookup_variable(decl) {
                            if let Some(info) = self.ctx.variables().get(var_id) {
                                if !self.type_props.is_copy(info.type_id) {
                                    self.ctx.error(
                                        format!(
                                            "لا يمكن استخدام \"{}\" كاملاً بعد نقل حقل منه",
                                            self.sym_str(name)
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

        // R3-B.3: read-access check for a bare-variable read (closes P2 gap):
        // reading a variable directly while a mutable borrow of it is live errors.
        self.access_read(arena, id);
        ((), WalkControl::Continue)
    }

    fn visit_expression_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        expression: NodeId,
    ) -> ((), WalkControl) {
        self.visit_node(arena, expression);
        ((), WalkControl::Continue)
    }

    fn visit_infix_expression(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        left: NodeId,
        operator: SymbolId,
        right: NodeId,
    ) -> ((), WalkControl) {
        let op_str = self.sym_str(operator);
        self.visit_node(arena, right);

        if op_str == "=" {
            // `ب = &أ` — record the holder→borrowed association for NLL/dangling.
            if let Node::ReferenceExpression { target, .. } = arena.get(right) {
                if let (
                    Node::Identifier { name: holder, .. },
                    Node::Identifier {
                        name: target_name, ..
                    },
                ) = (arena.get(left), arena.get(*target))
                {
                    self.ref_holders
                        .entry(*holder)
                        .or_default()
                        .push(*target_name);
                    // R3-B.4 (NLL): bind the borrow (created while visiting
                    // `right`) to holder `ب` so its end =
                    // max(last_use(أ), last_use(ب)).
                    if let Some((holder_decl, _)) = self.scope_resolve(*holder) {
                        if let Some(holder_var_id) = self.ctx.lookup_variable(holder_decl) {
                            self.ctx.bind_last_borrow_to_holder(holder_var_id);
                        }
                    }
                }
            }
            // R6: `ح = بنية { حقل: &س }` — a reference stored inside a struct
            // literal registers the holder relation (dangling/escape tracking).
            if let (Node::Identifier { name: holder, .. }, Node::StructLiteral { .. }) =
                (arena.get(left), arena.get(right))
            {
                let mut targets = Vec::new();
                self.collect_ref_targets(arena, right, &mut targets);
                if !targets.is_empty() {
                    let entry = self.ref_holders.entry(*holder).or_default();
                    for t in targets {
                        entry.push(t);
                    }
                    if let Some((holder_decl, _)) = self.scope_resolve(*holder) {
                        if let Some(holder_var_id) = self.ctx.lookup_variable(holder_decl) {
                            self.ctx.bind_last_borrow_to_holder(holder_var_id);
                        }
                    }
                }
            }
            if let Node::Identifier { name, .. } = arena.get(left) {
                // R3-B.4: the target of `=` is a WRITE, not a use. Record no
                // last-use here (a write must not extend a borrow's life through
                // itself) and skip the read-access path — `can_mutate_variable`
                // validates the mutation against live borrows.
                //
                // AO-ARENA-FIELD-REINIT-01: assigning the whole variable
                // overwrites every field of it, so no field of this holder can
                // still be moved out. Clearing before the write is applied keeps
                // this pass in step with the legacy snapshot, where a whole-place
                // re-init is lossless (WP-D D5), and with the gate, which already
                // Accepts the same shape after drop elaboration.
                self.moved_fields.remove(name);
                // AO-ARENA-USE-AFTER-MOVE-ON-ASSIGN-01: a whole-place assignment
                // `dest = src` transfers ownership of `src` when `src` is not a
                // Copy type, mirroring the declaration rule above. Without this,
                // a later read of `src` is not flagged as use-after-move, while
                // the legacy route rejects it.
                if let Node::Identifier { name: src_name, .. } = arena.get(right) {
                    if let Some((src_decl, _)) = self.scope_resolve(*src_name) {
                        if let Some(src_var_id) = self.ctx.lookup_variable(src_decl) {
                            if let Some(src_info) = self.ctx.variables().get(src_var_id) {
                                let src_is_copy = self.type_props.is_copy(src_info.type_id);
                                if !src_is_copy {
                                    if self
                                        .moved_fields
                                        .get(src_name)
                                        .map_or(false, |s| !s.is_empty())
                                    {
                                        self.ctx.error(
                                            format!(
                                                "لا يمكن نقل الهيكل \"{}\" بعد نقل حقل منه",
                                                self.sym_str(*src_name)
                                            ),
                                            Some(right),
                                        );
                                    } else {
                                        self.resolve_and_move(arena, *src_name, 0xFFFF, right);
                                    }
                                }
                            }
                        }
                    }
                }
                self.resolve_and_assign(arena, *name, left);
            } else {
                // R3-B.3: place-based write access for field/index/deref targets.
                // Validate first (D3), then kill the borrows that certainly
                // conflict (D4) — state is only changed on a passing access.
                let mut write_accepted = false;
                if let Some(place) = self.resolve_place_from_node(arena, left) {
                    let loc = self.loc_for(arena, left);
                    write_accepted = self.ctx.check_access(&place, AccessKind::Write, left, loc);
                    if write_accepted {
                        self.ctx.kill_borrows_on_access(&place, loc);
                    }
                }
                // AO-ARENA-FIELD-REINIT-01: a store to a projected place
                // RE-INITIALISES exactly that cell, so the moved-out fact for it
                // dies with the overwrite. The clear must happen before the left
                // side is visited: visiting a field access *reads* the cell, and
                // the use checks (the field-use guard and the whole-holder guards
                // that ask whether any field is still moved) would otherwise
                // refuse a program whose field is live again — a false reject,
                // measured as an end-to arena failure on the
                // move-field-then-reassign fixture. Gated on the same passing
                // access as the borrow kill above: if the write itself is
                // rejected, the moved state stays and the diagnosis stands.
                if write_accepted {
                    if let Node::FieldAccess { object, field, .. } = arena.get(left) {
                        if let Node::Identifier { name, .. } = arena.get(*object) {
                            if let Some(moved) = self.moved_fields.get_mut(name) {
                                moved.remove(field);
                            }
                        }
                    }
                }
                // Place targets still read the object/pointer being written
                // through, so visit them (records the holder's last use).
                // The write access above already checked the full place; suppress
                // the target's read-access check so a refused write is not reported
                // a second time as a read at the same site (holder-still-live).
                let prev_suppress = self.suppress_read_access;
                self.suppress_read_access = true;
                self.visit_node(arena, left);
                self.suppress_read_access = prev_suppress;
            }
        } else {
            self.visit_node(arena, left);
        }
        ((), WalkControl::Continue)
    }

    // ── Borrowing ───────────────────────────────────────────────

    fn visit_reference_expression(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        target: NodeId,
        mutable: bool,
    ) -> ((), WalkControl) {
        // R3-B.3: visit the target BEFORE registering the borrow so that
        // `&متحرك س` / `&س` never self-conflict with the new borrow. The
        // target's read is checked against *existing* borrows only.
        // R3-B.4: the target is not a *use* — suppressing its last-use record
        // keeps an older borrow of the same place from being extended to this
        // reborrow site (T16), while use-after-move is still checked.
        let prev = self.suppress_last_use;
        self.suppress_last_use = true;
        self.visit_node(arena, target);
        self.suppress_last_use = prev;
        // Bare identifiers keep the legacy path (scope-active check + ref_holders);
        // every other target (fields, indices, derefs) goes through the real
        // Place lowering (R3-B.1) and borrow registration (R3-B.2).
        match arena.get(target) {
            Node::Identifier { name, .. } => {
                self.resolve_and_borrow(arena, *name, target, mutable);
            }
            _ => {
                let kind = if mutable {
                    BorrowKind::Mutable
                } else {
                    BorrowKind::Shared
                };
                if let Some(place) = self.resolve_place_from_node(arena, target) {
                    self.ctx
                        .register_borrow(place, kind, target, self.loc_for(arena, target));
                }
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_dereference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
    ) -> ((), WalkControl) {
        self.check_dangling_use(arena, id, target);
        self.visit_node(arena, target);
        ((), WalkControl::Continue)
    }

    fn visit_prefix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        operator: SymbolId,
        right: NodeId,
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
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        field: SymbolId,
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
        // R3-B.3: the full-place read is checked here (`كائن.أ`), and the
        // object's own visit is suppressed so `كائن` is not double-accounted.
        self.access_read(arena, id);
        self.suppress_read_access = true;
        self.visit_node(arena, object);
        self.suppress_read_access = false;
        ((), WalkControl::Continue)
    }

    fn visit_index_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        index: NodeId,
    ) -> ((), WalkControl) {
        // R3-B.3: full-place read check (`ق[i]`), object suppressed, index read
        // normally (it is a value read, not part of the path).
        self.access_read(arena, id);
        self.suppress_read_access = true;
        self.visit_node(arena, left);
        self.suppress_read_access = false;
        self.visit_node(arena, index);
        ((), WalkControl::Continue)
    }

    // ── Call expression ─────────────────────────────────────────

    fn visit_call_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        function: NodeId,
        arguments: &[NodeId],
        generic_args: &[NodeId],
    ) -> ((), WalkControl) {
        self.visit_node(arena, function);
        // AO-TEMPORARY-BORROW-REGION-01: remember which borrows each argument
        // created, so a reference-typed argument can be ended with the call.
        let mut temp_arg_borrows: Vec<usize> = Vec::new();
        for &a in arguments {
            let mark = self.ctx.borrow_mark();
            self.visit_node(arena, a);
            if matches!(arena.get(a), Node::ReferenceExpression { .. }) {
                temp_arg_borrows.extend(self.ctx.borrows_since(mark));
            }
        }

        let callee = match arena.get(function) {
            Node::Identifier { name, .. } => Some(*name),
            _ => None,
        };

        let axis_wired = self.ownership_signatures.is_some();
        let modes: Option<Vec<ParamOwnership>> = match (&self.ownership_signatures, callee) {
            (Some(signatures), Some(name)) => signatures.get(&name).cloned(),
            _ => None,
        };

        if axis_wired {
            // AO-OWNERSHIP-SIGNATURE-AXIS-01: the authority decides what the
            // call does to each argument. A callee with no entry gets NO
            // invented effect — the arena's whole-program check owns the
            // missing-signature report (E30010, once per name).
            if let Some(modes) = modes {
                let mut borrows: Vec<usize> = Vec::new();
                for (i, &arg) in arguments.iter().enumerate() {
                    let Some(mode) = modes.get(i) else { continue };
                    // Legacy contract: the argument side is judged only for
                    // a bare place; a compound argument (`&س`, `ن.ح`) is
                    // handled by its own expression visit.
                    let Node::Identifier { name: arg_name, .. } = arena.get(arg) else {
                        continue;
                    };
                    let Some((decl, _)) = self.scope_resolve(*arg_name) else {
                        continue;
                    };
                    let Some(var_id) = self.ctx.lookup_variable(decl) else {
                        continue;
                    };
                    match mode {
                        ParamOwnership::Borrow | ParamOwnership::MutBorrow => {
                            let loc = self.loc_for(arena, arg);
                            let borrowed = if *mode == ParamOwnership::MutBorrow {
                                self.ctx.borrow_mutable(var_id, arg, loc)
                            } else {
                                self.ctx.borrow_shared(var_id, arg, loc)
                            };
                            if borrowed {
                                if let Some(bid) = self.ctx.last_borrow_id() {
                                    borrows.push(bid);
                                }
                            }
                        }
                        // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: a by-value
                        // argument is a READ of caller memory, not a
                        // transfer (the lowered operand stays `Copy`). A
                        // Copy parameter adds nothing either — the visit
                        // above already accounted for the read.
                        ParamOwnership::Move | ParamOwnership::Copy => {}
                    }
                }
                // The borrow lasts only for the call, and ends exactly the
                // borrows this call created (never a holder's own).
                let end = self.loc_for(arena, id);
                for bid in borrows {
                    self.ctx.end_borrow(bid, end);
                }
            }
        } else {
            // Pre-axis behaviour, kept for harnesses that have not wired the
            // axis.
            for &a in arguments {
                if let Node::Identifier { name, .. } = arena.get(a) {
                    if let Some((decl, _)) = self.scope_resolve(*name) {
                        if let Some(var_id) = self.ctx.lookup_variable(decl) {
                            let arg_local = self.ctx.variables().get(var_id).map(|i| i.local_id);
                            let arg_moves = self
                                .ctx
                                .variables()
                                .get(var_id)
                                .map(|info| !self.type_props.is_copy(info.type_id))
                                .unwrap_or(false);
                            if arg_moves {
                                if self.moved_fields.get(name).map_or(false, |s| !s.is_empty()) {
                                    self.ctx.error(
                                        format!(
                                            "لا يمكن نقل الهيكل \"{}\" بعد نقل حقل منه",
                                            self.sym_str(*name)
                                        ),
                                        Some(a),
                                    );
                                } else {
                                    self.resolve_and_move(arena, *name, 0xFFFF, a);
                                    // AO-LOOP-MOVE-01: with the axis unwired this
                                    // recorded transfer is the pre-axis guess.
                                    // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01 says a
                                    // by-value argument is a READ, so it must not
                                    // be read back as a per-iteration move.
                                    if let Some(local) = arg_local {
                                        self.record_non_transfer_move(local);
                                    }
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

        // AO-TEMPORARY-BORROW-REGION-01: a reference-typed argument
        // (`زِد(&متحرك ج)`) borrows its place only for the call. The axis above
        // already applies exactly this rule to a bare-place argument ("The borrow
        // lasts only for the call"), but a `&x` argument goes through
        // `visit_reference_expression`, which registers a borrow with no holder —
        // and `nll_end_for` extends a holder-less borrow to the borrowed
        // variable's own last use, which is the very access that comes next. The
        // following read/write of `ج` was therefore reported as
        // UseWhileBorrowed/MutateWhileBorrowed and the program refused: the
        // refusal was itself the defect (the legacy route and the lowered code
        // both run it). Ending the temporary at the call restores the region the
        // language means, and it is scoped narrowly: only borrows that stayed
        // unholdered are ended, so a reference bound to a holder variable
        // (`متغير ر = &متحرك ج`) keeps its holder-based region — and a reference
        // buried inside a compound argument (`ه { حقل: &س }`, which the callee can
        // store) is not touched here either.
        if !temp_arg_borrows.is_empty() {
            let end = self.loc_for(arena, id);
            for bid in temp_arg_borrows {
                if self.ctx.borrow_is_unholdered(bid) {
                    self.ctx.end_borrow(bid, end);
                }
            }
        }
        ((), WalkControl::Continue)
    }

    // ── Return ──────────────────────────────────────────────────

    fn visit_break_statement(&mut self, _arena: &Arena<Node>, _id: NodeId) -> ((), WalkControl) {
        self.handle_break();
        ((), WalkControl::Continue)
    }

    fn visit_continue_statement(&mut self, _arena: &Arena<Node>, _id: NodeId) -> ((), WalkControl) {
        self.handle_continue();
        ((), WalkControl::Continue)
    }

    fn visit_return_statement(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        value: Option<NodeId>,
    ) -> ((), WalkControl) {
        // R1 (F-OWN-002): the returned value is visited exactly ONCE.
        // Reading then moving mirrors call/let: a Copy identifier is a pure
        // read (no move marking), a non-Copy identifier is one move with no
        // re-read — the previous code moved first and then re-visited the
        // same node, producing a spurious UseAfterMove.
        if let Some(v) = value {
            self.visit_node(arena, v);
            if let Node::Identifier { name, .. } = arena.get(v) {
                if let Some((decl, _)) = self.scope_resolve(*name) {
                    if let Some(var_id) = self.ctx.lookup_variable(decl) {
                        if let Some(info) = self.ctx.variables().get(var_id) {
                            if !self.type_props.is_copy(info.type_id) {
                                if self.moved_fields.get(name).map_or(false, |s| !s.is_empty()) {
                                    self.ctx.error(
                                        format!(
                                            "لا يمكن نقل الهيكل \"{}\" بعد نقل حقل منه",
                                            self.sym_str(*name)
                                        ),
                                        Some(v),
                                    );
                                } else {
                                    let returned_local =
                                        self.ctx.variables().get(var_id).map(|i| i.local_id);
                                    self.resolve_and_move(arena, *name, 0xFFFF, v);
                                    // AO-LOOP-MOVE-01: a `ارجع` leaves the
                                    // function, so the transfer cannot repeat on
                                    // a second iteration.
                                    if let Some(local) = returned_local {
                                        self.record_non_transfer_move(local);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // R5: returning a reference whose target is a variable declared
            // inside the current function body escapes the function scope —
            // the target is dropped when the function returns (E0515).
            if let Node::ReferenceExpression { target, .. } = arena.get(v) {
                if let Node::Identifier { name, .. } = arena.get(*target) {
                    if let Some((_, target_scope)) = self.scope_resolve(*name) {
                        if let Some(function_scope) = self.function_scope_stack.last() {
                            if target_scope > *function_scope {
                                self.ctx.error(
                                    format!(
                                        "لا يمكن إرجاع مرجع إلى المتغير المحلي '{}' (يهرب نطاق الدالة)",
                                        self.sym_str(*name),
                                    ),
                                    Some(v),
                                );
                            }
                        }
                    }
                }
            }
        }
        // AO-BRANCH-JOIN-02: `ارجع` leaves the function, so the statements the
        // walk would otherwise read next are unreachable.
        if self.is_reachable() {
            self.flow = Flow::Return;
        }
        ((), WalkControl::Continue)
    }

    // ── Pattern bindings (P0-B) ────────────────────────────────

    /// P0-B: Declare a pattern binding using the canonical declaration path.
    /// Called when visiting `PatternIdentifier` inside a `ConditionalBranchKind::Pattern`.
    /// The binding is declared as immutable; type defaults to move-type (type_id 0,
    /// non-Copy) which is conservative — correct for non-Copy discriminants and may
    /// produce false-positive move errors for Copy discriminants (sound but imprecise).
    fn visit_pattern_identifier(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> ((), WalkControl) {
        if self.current_pattern_discriminant.is_some() {
            let name_str = self.sym_str(name);
            // type_id 0: unregistered → TypePropertyMap::get returns move_type() (non-Copy).
            // Conservative: treats the binding as non-Copy, which is correct for
            // Option<نص>, Option<هيكل>, etc. May over-reject for Option<عدد> but
            // that's sound (no use-after-move possible).
            let type_id = 0usize;
            let props = self.type_props.get(type_id);
            self.ctx.declare_variable(
                name,
                id,
                type_id,
                self.scope_stack.len(),
                SpanId(0xFFFF),
                false,
                &name_str,
                props,
            );
            self.scope_declare(name, id);
        }
        ((), WalkControl::Continue)
    }

    // ── Default ─────────────────────────────────────────────────

    fn visit_default(&mut self, _arena: &Arena<Node>, _id: NodeId) -> ((), WalkControl) {
        ((), WalkControl::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::InternPool;

    /// Build a pass with one declared variable `س` (local_id 0) already in scope.
    fn pass_with_variable(
        pass: &mut OwnershipPass,
        arena: &mut Arena<Node>,
        pool: &mut InternPool,
    ) {
        let name = pool.intern("س");
        let decl = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        pass.symbol_strings.insert(name, "س".to_string());
        pass.ctx.declare_variable(
            name,
            decl,
            0,
            0,
            SpanId(0),
            false,
            "س",
            crate::type_properties::TypeProperties::copy_type(),
        );
        pass.scope_declare(name, decl);
    }

    #[test]
    fn ownership_place_lowering_variable() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let use_node = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, use_node)
            .expect("identifier lowers");
        assert_eq!(place, Place::Variable(0));
    }

    #[test]
    fn ownership_place_lowering_field() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let field = pool.intern("أ");
        pass.symbol_strings.insert(field, "أ".to_string());
        let object = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let field_access = arena.alloc(Node::FieldAccess {
            object,
            field,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, field_access)
            .expect("field lowers");
        assert_eq!(
            place,
            Place::Field {
                receiver: Box::new(Place::Variable(0)),
                field: "أ".to_string(),
            }
        );
    }

    #[test]
    fn ownership_place_lowering_nested_field() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let outer = pool.intern("أ");
        let inner = pool.intern("ب");
        pass.symbol_strings.insert(outer, "أ".to_string());
        pass.symbol_strings.insert(inner, "ب".to_string());
        let object = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let inner_acc = arena.alloc(Node::FieldAccess {
            object,
            field: inner,
            span: SpanId(0),
        });
        let outer_acc = arena.alloc(Node::FieldAccess {
            object: inner_acc,
            field: outer,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, outer_acc)
            .expect("nested field lowers");
        assert_eq!(
            place,
            Place::Field {
                receiver: Box::new(Place::Field {
                    receiver: Box::new(Place::Variable(0)),
                    field: "ب".to_string(),
                }),
                field: "أ".to_string(),
            }
        );
    }

    #[test]
    fn ownership_place_lowering_constant_index() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let object = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let index_lit = arena.alloc(Node::NumberLiteral {
            value: 5,
            span: SpanId(0),
        });
        let index_expr = arena.alloc(Node::IndexExpression {
            left: object,
            index: index_lit,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, index_expr)
            .expect("index lowers");
        assert_eq!(
            place,
            Place::ConstantIndex {
                receiver: Box::new(Place::Variable(0)),
                offset: 5,
                min_length: 0,
                from_end: false,
            }
        );
    }

    #[test]
    fn ownership_place_lowering_variable_index() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let idx_name = pool.intern("م");
        let idx_decl = arena.alloc(Node::Identifier {
            name: idx_name,
            span: SpanId(0),
        });
        pass.symbol_strings.insert(idx_name, "م".to_string());
        pass.ctx.declare_variable(
            idx_name,
            idx_decl,
            0,
            0,
            SpanId(0),
            false,
            "م",
            crate::type_properties::TypeProperties::copy_type(),
        );
        pass.scope_declare(idx_name, idx_decl);

        let object = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let idx_use = arena.alloc(Node::Identifier {
            name: idx_name,
            span: SpanId(0),
        });
        let index_expr = arena.alloc(Node::IndexExpression {
            left: object,
            index: idx_use,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, index_expr)
            .expect("index lowers");
        assert_eq!(
            place,
            Place::Index {
                receiver: Box::new(Place::Variable(0)),
                index: 1,
            }
        );
    }

    #[test]
    fn ownership_place_lowering_deref_node() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let target = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let deref = arena.alloc(Node::DereferenceExpression {
            target,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, deref)
            .expect("deref lowers");
        assert_eq!(
            place,
            Place::Deref {
                receiver: Box::new(Place::Variable(0)),
            }
        );
    }

    #[test]
    fn ownership_place_lowering_prefix_star() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let name = pool.intern("س");
        let star = pool.intern("*");
        pass.symbol_strings.insert(star, "*".to_string());
        let target = arena.alloc(Node::Identifier {
            name,
            span: SpanId(0),
        });
        let prefix = arena.alloc(Node::PrefixExpression {
            operator: star,
            right: target,
            span: SpanId(0),
        });

        let place = pass
            .resolve_place_from_node(&arena, prefix)
            .expect("prefix * lowers");
        assert_eq!(
            place,
            Place::Deref {
                receiver: Box::new(Place::Variable(0)),
            }
        );
    }

    #[test]
    fn ownership_place_lowering_unknown_identifier() {
        let pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();

        let ghost = pool.intern("غ");
        let ghost_use = arena.alloc(Node::Identifier {
            name: ghost,
            span: SpanId(0),
        });

        assert!(pass.resolve_place_from_node(&arena, ghost_use).is_none());
    }

    #[test]
    fn ownership_place_lowering_non_place_node() {
        let mut pass = OwnershipPass::new();
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        pass_with_variable(&mut pass, &mut arena, &mut pool);

        let lit = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: SpanId(0),
        });
        assert!(pass.resolve_place_from_node(&arena, lit).is_none());

        let neg = pool.intern("-");
        pass.symbol_strings.insert(neg, "-".to_string());
        let prefix = arena.alloc(Node::PrefixExpression {
            operator: neg,
            right: lit,
            span: SpanId(0),
        });
        assert!(pass.resolve_place_from_node(&arena, prefix).is_none());
    }
}
