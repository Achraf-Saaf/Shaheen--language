//! Adapter layer between `SemanticArena` / `OwnershipPass` and `ownership::OwnershipSystem`.
//!
//! # Why an adapter?
//! - Isolates `semantic_arena.rs` from changes to `ownership.rs`
//! - Translates `VariableId` → `LocalId` (with shadowing support)
//! - Translates `TypeId` → `TypeProperties` (Copy / Move / Drop)
//! - Registers variables, tracks borrows, manages scopes
//! - Can be tested independently from the full semantic pipeline

use crate::intern::{NodeId, SpanId, SymbolId};
use crate::ownership::{BorrowKind, LocalId, OwnershipSystem};
use crate::type_properties::TypePropertyMap;
use crate::variable_id::{VariableId, VariableTable};
use crate::ast::Span;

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
    /// Maps TypeId → Copy/Move/Drop properties.
    type_props: TypePropertyMap,
    /// Next available LocalId.
    next_local_id: usize,
    /// Accumulated diagnostics.
    diagnostics: Vec<OwnershipDiagnostic>,
    /// Whether analysis has been valid so far.
    pub valid: bool,
}

impl OwnershipContext {
    pub fn new() -> Self {
        let system = OwnershipSystem::new();
        OwnershipContext {
            system,
            variables: VariableTable::new(),
            type_props: TypePropertyMap::new(),
            next_local_id: 0,
            diagnostics: Vec::new(),
            valid: true,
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
    pub fn declare_variable(
        &mut self,
        symbol: SymbolId,
        node: NodeId,
        type_id: usize,
        scope_id: usize,
        span: SpanId,
        is_mutable: bool,
        name_str: &str,
    ) -> VariableId {
        let local_id = self.next_local_id;
        self.next_local_id += 1;

        let props = self.type_props.get(type_id);
        self.system.declare_variable(local_id, name_str, is_mutable, dummy_span());
        if props.is_copy {
            self.system.mark_no_drop(local_id);
        }

        self.variables.declare(symbol, name_str, node, type_id, scope_id, span, is_mutable, local_id)
    }

    // ── Variable use ───────────────────────────────────────────────

    /// Check if a variable can be used (not moved).
    /// Returns true if OK, false if error was emitted.
    pub fn check_use_variable(&mut self, var_id: VariableId, node: NodeId) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.can_use_variable(info.local_id, dummy_span()) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن استخدام المتغير: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Move a variable's value to another location.
    pub fn move_variable(&mut self, from: VariableId, to: LocalId, node: NodeId) -> bool {
        let info = match self.variables.get(from) {
            Some(i) => i,
            None => return true,
        };
        match self.system.move_variable(info.local_id, to, dummy_span()) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن نقل الملكية: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Update the last use of a variable (for NLL).
    pub fn update_last_use(&mut self, var_id: VariableId) {
        if let Some(info) = self.variables.get(var_id) {
            self.system.update_last_use(info.local_id, dummy_span());
        }
    }

    // ── Borrowing ──────────────────────────────────────────────────

    /// Create a shared borrow (`&T`).
    pub fn borrow_shared(&mut self, var_id: VariableId, node: NodeId) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(info.local_id, &info.name, BorrowKind::Shared, dummy_span()) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Create a mutable borrow (`&mut T`).
    pub fn borrow_mutable(&mut self, var_id: VariableId, node: NodeId) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(info.local_id, &info.name, BorrowKind::Mutable, dummy_span()) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة المتغيرة: {:?}", e), Some(node));
                false
            }
        }
    }

    // ── Type properties ────────────────────────────────────────────

    pub fn type_props_mut(&mut self) -> &mut TypePropertyMap {
        &mut self.type_props
    }

    pub fn type_props(&self) -> &TypePropertyMap {
        &self.type_props
    }

    // ── Diagnostics ────────────────────────────────────────────────

    pub fn error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        self.diagnostics.push(OwnershipDiagnostic { message: msg, node });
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
}

impl Default for OwnershipContext {
    fn default() -> Self {
        Self::new()
    }
}
