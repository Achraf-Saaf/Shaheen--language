//! Adapter layer between `SemanticArena` / `OwnershipPass` and `ownership::OwnershipSystem`.
//!
//! # Why an adapter?
//! - Isolates `semantic_arena.rs` from changes to `ownership.rs`
//! - Translates `VariableId` → `LocalId` (with shadowing support)
//! - Translates `TypeId` → `TypeProperties` (Copy / Move / Drop)
//! - Registers variables, tracks borrows, manages scopes
//! - Can be tested independently from the full semantic pipeline

use crate::ast::Span;
use crate::intern::{NodeId, SpanId, SymbolId};
use crate::ownership::{
    AccessKind, BorrowKind, Lifetime, LocalId, Location, OwnershipSnapshot, OwnershipSystem, Place,
};
use crate::type_properties::TypeProperties;
use crate::variable_id::{VariableId, VariableTable};

fn dummy_span() -> Span {
    Span::new(0, 0)
}

/// Errors produced by the ownership analysis.
#[derive(Debug, Clone)]
pub struct OwnershipDiagnostic {
    pub message: String,
    pub node: Option<NodeId>,
}

/// Adapter wrapping `OwnershipSystem` with arena-aware identifier mapping.
pub struct OwnershipContext {
    /// The core ownership engine (from ownership.rs).
    system: OwnershipSystem,
    /// Maps VariableId ↔ VariableInfo.
    variables: VariableTable,
    /// Next available LocalId.
    next_local_id: usize,
    /// Accumulated diagnostics.
    diagnostics: Vec<OwnershipDiagnostic>,
    /// Whether analysis has been valid so far.
    pub valid: bool,
    /// R3-B.4: the borrow_id created by the most recent successful
    /// `borrow_shared` / `borrow_mutable` / `register_borrow` call. Used to
    /// associate a borrow with its reference-variable holder (NLL last-use).
    last_borrow: Option<usize>,
    /// Monotonic counter for NLL ordering — stamps every location that passes
    /// through the context so that `nll_end_for` can distinguish operations
    /// even when source spans are all `(0, 0)` (NullResolver).
    visit_seq: usize,
}

impl OwnershipContext {
    pub fn new() -> Self {
        let system = OwnershipSystem::new();
        OwnershipContext {
            system,
            variables: VariableTable::new(),
            next_local_id: 0,
            diagnostics: Vec::new(),
            valid: true,
            last_borrow: None,
            visit_seq: 1,
        }
    }

    /// Stamp a location with the next sequence number when it's a dummy (0,0).
    /// This ensures NLL can distinguish temporally ordered operations even
    /// when source spans are all identical.
    fn stamp(&mut self, location: Location) -> Location {
        if location.line == 0 && location.column == 0 && location.seq == 0 {
            let s = self.visit_seq;
            self.visit_seq += 1;
            Location::new_with_seq(0, 0, s)
        } else {
            location
        }
    }

    // ── Scope management ───────────────────────────────────────────

    pub fn enter_scope(&mut self) {
        self.system.enter_scope();
    }

    pub fn exit_scope(&mut self) {
        let _dropped = self.system.exit_scope();
    }

    // ── Variable declaration ───────────────────────────────────────

    /// Declare a new variable, returning its `VariableId`.
    /// A2.3: Takes TypeProperties directly (no internal TypePropertyMap).
    pub fn declare_variable(
        &mut self,
        symbol: SymbolId,
        node: NodeId,
        type_id: usize,
        scope_id: usize,
        span: SpanId,
        is_mutable: bool,
        name_str: &str,
        props: TypeProperties,
    ) -> VariableId {
        let local_id = self.next_local_id;
        self.next_local_id += 1;

        self.system
            .declare_variable(local_id, name_str, is_mutable, dummy_span());
        if props.is_copy {
            self.system.mark_no_drop(local_id);
        }

        self.variables.declare(
            symbol, name_str, node, type_id, scope_id, span, is_mutable, local_id,
        )
    }

    // ── Variable use ───────────────────────────────────────────────

    /// Check if a variable can be used (not moved).
    /// Returns true if OK, false if error was emitted.
    pub fn check_use_variable(
        &mut self,
        var_id: VariableId,
        node: NodeId,
        location: Location,
    ) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self
            .system
            .can_use_variable(info.local_id, location.to_span())
        {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن استخدام المتغير: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Move a variable's value to another location.
    pub fn move_variable(
        &mut self,
        from: VariableId,
        to: LocalId,
        node: NodeId,
        location: Location,
    ) -> bool {
        let stamped = self.stamp(location);
        let info = match self.variables.get(from) {
            Some(i) => i,
            None => return true,
        };
        match self.system.move_variable(info.local_id, to, stamped) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن نقل الملكية: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Update the last use of a variable (for NLL).
    pub fn update_last_use(&mut self, var_id: VariableId, location: Location) {
        let stamped = self.stamp(location);
        if let Some(info) = self.variables.get(var_id) {
            self.system.update_last_use(info.local_id, stamped);
        }
    }

    // ── Borrowing ──────────────────────────────────────────────────

    /// Create a shared borrow (`&T`).
    pub fn borrow_shared(&mut self, var_id: VariableId, node: NodeId, location: Location) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(
            info.local_id,
            &info.name,
            BorrowKind::Shared,
            location.to_span(),
        ) {
            Ok(id) => {
                self.last_borrow = Some(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Create a mutable borrow (`&mut T`).
    pub fn borrow_mutable(&mut self, var_id: VariableId, node: NodeId, location: Location) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(
            info.local_id,
            &info.name,
            BorrowKind::Mutable,
            location.to_span(),
        ) {
            Ok(id) => {
                self.last_borrow = Some(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة المتغيرة: {:?}", e), Some(node));
                false
            }
        }
    }

    /// R3-B.4: associate the most recently created borrow with its holder
    /// variable (`متغير ب = &أ` / `ب = &أ`). This is how NLL learns that the
    /// borrow of `أ` ends at `max(last_use(أ), last_use(ب))`.
    pub fn bind_last_borrow_to_holder(&mut self, holder: VariableId) {
        let holder_local = match self.variables.get(holder).map(|i| i.local_id) {
            Some(l) => l,
            None => return,
        };
        if let Some(bid) = self.last_borrow {
            self.system.set_borrow_holder(bid, holder_local);
        }
    }

    /// R3-B.4: whether the reference variable `var_id` still holds at least one
    /// LIVE borrow at `location`. Used by the deref check to report
    /// "استخدام مرجع بعد انتهاء استعارته" (using a reference after its borrow
    /// ended).
    pub fn holder_borrows_live(&self, var_id: VariableId, location: Location) -> bool {
        match self.variables.get(var_id).map(|i| i.local_id) {
            Some(local) => self.system.holder_borrows_live(local, location),
            None => true,
        }
    }

    /// Check if a variable can be mutated (assigned to).
    pub fn can_mutate_variable(&mut self, var_id: VariableId, node: NodeId, location: Location) {
        if let Some(info) = self.variables.get(var_id) {
            if let Err(e) = self
                .system
                .can_mutate_variable(info.local_id, location.to_span())
            {
                self.error(format!("لا يمكن تعديل المتغير: {:?}", e), Some(node));
            }
        }
    }

    /// Whether a variable has been moved.
    pub fn is_moved(&self, var_id: VariableId) -> bool {
        self.variables
            .get(var_id)
            .map(|i| self.system.is_moved(i.local_id))
            .unwrap_or(false)
    }

    /// Whether a variable has been dropped (its scope exited).
    pub fn is_dropped(&self, var_id: VariableId) -> bool {
        self.variables
            .get(var_id)
            .map(|i| self.system.is_dropped(i.local_id))
            .unwrap_or(false)
    }

    /// Re-initialize a moved variable (assignment to a moved var is allowed).
    pub fn reinitialize(&mut self, var_id: VariableId) {
        if let Some(info) = self.variables.get(var_id) {
            self.system.mark_reinitialized(info.local_id);
        }
    }

    /// End all active borrows of a variable (NLL: borrow ends at last use).
    pub fn end_borrows_at_last_use(&mut self, var_id: VariableId, location: Location) {
        if let Some(info) = self.variables.get(var_id) {
            self.system.end_borrows_at_last_use(info.local_id, location);
        }
    }

    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: end exactly one borrow (the id returned
    /// by the most recent successful `borrow_shared` / `borrow_mutable` /
    /// `register_borrow`). A call-argument borrow lasts only for the call, and
    /// must not end an unrelated borrow a holder still owns of the same local.
    pub fn end_borrow(&mut self, borrow_id: usize, location: Location) {
        let stamped = self.stamp(location);
        self.system.end_borrow(borrow_id, stamped);
    }

    /// The id of the most recent successful borrow, if any.
    pub fn last_borrow_id(&self) -> Option<usize> {
        self.last_borrow
    }

    // ── Place-based borrowing (R3-B.2) ─────────────────────────────

    /// Register a borrow on a real `Place` (variable, field, index, deref).
    /// R3-B.2: this is the only path that creates a borrow for a non-identifier
    /// target. Returns `true` if OK, `false` if an error was emitted.
    pub fn register_borrow(
        &mut self,
        place: Place,
        kind: BorrowKind,
        node: NodeId,
        location: Location,
    ) -> bool {
        let lifetime = Lifetime::new("'a", location.to_span());
        let result = match kind {
            BorrowKind::Shared => self
                .system
                .borrow_shared(place, lifetime, location.to_span()),
            BorrowKind::Mutable => self
                .system
                .borrow_mutable(place, lifetime, location.to_span()),
        };
        match result {
            Ok(id) => {
                self.last_borrow = Some(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة: {:?}", e), Some(node));
                false
            }
        }
    }

    // ── Place-based access (R3-B.3) ───────────────────────────────

    /// Validate an access to a real `Place` (read/write/move/drop).
    /// R3-B.3: pure validation — does NOT change borrow state. Returns `true`
    /// if OK, `false` if an error was emitted.
    pub fn check_access(
        &mut self,
        place: &Place,
        kind: AccessKind,
        node: NodeId,
        location: Location,
    ) -> bool {
        let stamped = self.stamp(location);
        match self.system.check_access(place, kind, stamped) {
            Ok(_) => true,
            Err(e) => {
                let verb = match kind {
                    AccessKind::Read => "قراءة",
                    AccessKind::Write => "تعديل",
                    AccessKind::Move => "نقل",
                    AccessKind::Drop => "إسقاط",
                };
                self.error(format!("لا يمكن {} المكان: {:?}", verb, e), Some(node));
                false
            }
        }
    }

    /// Kill borrows that certainly conflict with a written/moved place.
    /// R3-B.3: state transition only — call AFTER `check_access` passed.
    pub fn kill_borrows_on_access(&mut self, place: &Place, location: Location) {
        self.system.kill_borrows_on_access(place, location);
    }

    // ── Branch analysis (R7: path-sensitive moves) ────────────────

    /// Capture the current ownership state (owners, moves, borrows).
    /// Used to analyze each branch of a conditional from the same pre-state.
    pub fn take_snapshot(&self) -> OwnershipSnapshot {
        self.system.take_snapshot()
    }

    /// Restore the system to a previously captured state.
    pub fn restore_snapshot(&mut self, snap: &OwnershipSnapshot) {
        self.system.restore_snapshot(snap);
    }

    /// Merge the end states of two mutually-exclusive branches.
    /// Union for moves/drops (a variable moved along either path is treated as
    /// moved afterwards), intersection for borrows (a borrow must outlive both
    /// paths to survive).
    pub fn merge_branch_states(
        &mut self,
        then_snap: &OwnershipSnapshot,
        else_snap: &OwnershipSnapshot,
    ) {
        self.system.merge_branch_states(then_snap, else_snap);
    }

    // ── Diagnostics ────────────────────────────────────────────────

    pub fn error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        self.diagnostics
            .push(OwnershipDiagnostic { message: msg, node });
    }

    pub fn diagnostics(&self) -> &[OwnershipDiagnostic] {
        &self.diagnostics
    }

    // ── Final validation ───────────────────────────────────────────

    pub fn validate(&self) -> Vec<OwnershipDiagnostic> {
        // Run the ownership system's own validation
        let _lifetime_errors = self.system.validate_all_lifetimes();
        let _constraint_errors = self.system.validate_lifetime_constraints();
        // For now, return accumulated diagnostics
        self.diagnostics.clone()
    }

    // ── Accessors ──────────────────────────────────────────────────

    pub fn variables(&self) -> &VariableTable {
        &self.variables
    }

    pub fn get_local_id(&self, var_id: VariableId) -> Option<LocalId> {
        self.variables.get(var_id).map(|i| i.local_id)
    }

    pub fn lookup_variable(&self, node: NodeId) -> Option<VariableId> {
        self.variables.lookup_by_node(node)
    }

    /// B.4.1: the last-use `Location` recorded for a variable (NLL), or `None`
    /// if the variable was never used. Returns the dummy (0, 0) location when
    /// no real spans are configured.
    pub fn last_use_of(&self, var_id: VariableId) -> Option<Location> {
        self.variables
            .get(var_id)
            .and_then(|i| self.system.get_last_use(i.local_id).copied())
    }
}

impl Default for OwnershipContext {
    fn default() -> Self {
        Self::new()
    }
}
