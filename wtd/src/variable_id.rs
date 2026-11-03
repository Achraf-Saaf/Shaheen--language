//! Unique variable identifiers for arena-based semantic analysis.
//!
//! Unlike `SymbolId` (a name string), `VariableId` uniquely identifies each
//! variable *declaration*, even when the same name is shadowed in nested scopes.
//!
//! # Chain
//! `NodeId → VariableId → VariableInfo` (LocalId, SymbolId, TypeId, ScopeId, SpanId)

use crate::intern::{NodeId, SpanId, SymbolId};
use std::collections::HashMap;

/// Unique identifier for a variable declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariableId(pub usize);

/// All metadata collected about a declared variable.
#[derive(Debug, Clone)]
pub struct VariableInfo {
    /// The LocalId assigned by the OwnershipSystem (from ownership.rs).
    pub local_id: usize,
    /// The symbol (interned name) of the variable.
    pub symbol: SymbolId,
    /// The human-readable name of the variable (for debug/error messages).
    pub name: String,
    /// The NodeId of the declaration statement.
    pub declaration: NodeId,
    /// The resolved TypeId (index into the arena type registry).
    pub type_id: usize,
    /// The scope in which the variable was declared.
    pub scope_id: usize,
    /// Source location of the declaration.
    pub span: SpanId,
    /// Whether the variable was declared as mutable.
    pub is_mutable: bool,
}

/// Table managing allocation and lookup of `VariableId` ↔ `VariableInfo`.
#[derive(Debug, Clone)]
pub struct VariableTable {
    variables: Vec<VariableInfo>,
    node_to_var: HashMap<NodeId, VariableId>,
}

impl VariableTable {
    pub fn new() -> Self {
        VariableTable {
            variables: Vec::new(),
            node_to_var: HashMap::new(),
        }
    }

    /// Allocate a new `VariableId` for a declaration.
    pub fn declare(
        &mut self,
        symbol: SymbolId,
        name: &str,
        declaration: NodeId,
        type_id: usize,
        scope_id: usize,
        span: SpanId,
        is_mutable: bool,
        local_id: usize,
    ) -> VariableId {
        let id = VariableId(self.variables.len());
        self.variables.push(VariableInfo {
            local_id,
            symbol,
            name: name.to_string(),
            declaration,
            type_id,
            scope_id,
            span,
            is_mutable,
        });
        self.node_to_var.insert(declaration, id);
        id
    }

    /// Look up `VariableInfo` by `VariableId`.
    pub fn get(&self, id: VariableId) -> Option<&VariableInfo> {
        self.variables.get(id.0)
    }

    /// Find `VariableId` from a declaration `NodeId`.
    pub fn lookup_by_node(&self, node: NodeId) -> Option<VariableId> {
        self.node_to_var.get(&node).copied()
    }

    /// Iterate over all registered variables.
    pub fn iter(&self) -> impl Iterator<Item = (VariableId, &VariableInfo)> {
        self.variables
            .iter()
            .enumerate()
            .map(|(i, info)| (VariableId(i), info))
    }

    pub fn len(&self) -> usize {
        self.variables.len()
    }

    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }
}

impl Default for VariableTable {
    fn default() -> Self {
        Self::new()
    }
}
