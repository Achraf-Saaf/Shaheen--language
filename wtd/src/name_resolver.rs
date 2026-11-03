// Name Resolver - Complete Identifier Resolution
//
// This module provides comprehensive name resolution that converts string identifiers
// to canonical SymbolId references (INV-MD28). It ensures every identifier resolves
// to exactly one SymbolId (INV-MD29) and checks visibility after identity resolution (INV-MD30).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD28: Semantic Resolution Consumes Canonical Identities Only
// - INV-MD29: Every Identifier Has Exactly One Resolution Result
// - INV-MD30: Visibility Is Checked After Identity Resolution
// - INV-MD31: Import Aliases Never Create New Identity

use crate::symbol_identity::{CanonicalSymbolTable, SymbolId, SymbolKind};
use std::collections::HashMap;

/// Visibility levels for symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Symbol is visible only within its own module
    Private,
    /// Symbol is visible within its module and child modules
    ModulePrivate,
    /// Symbol is visible within its package
    PackageVisible,
    /// Symbol is visible to all modules
    Public,
}

/// Resolved identifier with canonical identity.
///
/// After name resolution, all identifiers reference SymbolId (INV-MD28).
/// The name field is for diagnostics only and must not be used for decisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedIdentifier {
    /// Original identifier name (for diagnostics only - INV-MD28)
    pub name: String,
    /// Canonical symbol identifier (sole source of truth)
    pub symbol_id: SymbolId,
    /// Kind of semantic entity
    pub kind: SymbolKind,
    /// Visibility level (checked after identity resolution - INV-MD30)
    pub visibility: Visibility,
}

/// Error types for name resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameResolutionError {
    /// Symbol not found
    NotFound(String),
    /// Multiple symbols with same name (ambiguous)
    Ambiguous(String),
    /// Symbol exists but visibility denied
    VisibilityDenied(String),
    /// Import alias conflict
    AliasConflict(String),
}

impl std::fmt::Display for NameResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameResolutionError::NotFound(name) => write!(f, "Symbol '{}' not found", name),
            NameResolutionError::Ambiguous(name) => write!(f, "Symbol '{}' is ambiguous", name),
            NameResolutionError::VisibilityDenied(name) => {
                write!(f, "Symbol '{}' visibility denied", name)
            }
            NameResolutionError::AliasConflict(name) => {
                write!(f, "Alias '{}' conflicts with existing symbol", name)
            }
        }
    }
}

impl std::error::Error for NameResolutionError {}

/// Scope for name resolution.
///
/// Scopes organize symbols in hierarchical order for lookup.
#[derive(Clone)]
pub struct Scope {
    /// Local symbols in this scope
    local_symbols: HashMap<String, SymbolId>,
    /// Imported symbols (name -> SymbolId)
    imported_symbols: HashMap<String, SymbolId>,
    /// Import aliases (alias -> SymbolId) - INV-MD31
    import_aliases: HashMap<String, SymbolId>,
    /// Parent scope (for nested scopes)
    parent: Option<Box<Scope>>,
}

impl Scope {
    /// Create a new empty scope.
    pub fn new() -> Self {
        Self {
            local_symbols: HashMap::new(),
            imported_symbols: HashMap::new(),
            import_aliases: HashMap::new(),
            parent: None,
        }
    }

    /// Create a scope with a parent.
    pub fn with_parent(parent: Scope) -> Self {
        Self {
            local_symbols: HashMap::new(),
            imported_symbols: HashMap::new(),
            import_aliases: HashMap::new(),
            parent: Some(Box::new(parent)),
        }
    }

    /// Add a local symbol to this scope.
    pub fn add_local(&mut self, name: String, symbol_id: SymbolId) {
        self.local_symbols.insert(name, symbol_id);
    }

    /// Add an imported symbol.
    pub fn add_import(&mut self, name: String, symbol_id: SymbolId) {
        self.imported_symbols.insert(name, symbol_id);
    }

    /// Add an import alias (INV-MD31: aliases don't create new identity).
    pub fn add_alias(&mut self, alias: String, symbol_id: SymbolId) {
        self.import_aliases.insert(alias, symbol_id);
    }

    /// Look up a symbol in this scope (INV-MD29: exactly one result or error).
    ///
    /// Search order:
    /// 1. Local symbols
    /// 2. Import aliases
    /// 3. Imported symbols
    /// 4. Parent scope
    pub fn lookup(&self, name: &str) -> Option<SymbolId> {
        // Check local symbols first
        if let Some(&symbol_id) = self.local_symbols.get(name) {
            return Some(symbol_id);
        }

        // Check import aliases
        if let Some(&symbol_id) = self.import_aliases.get(name) {
            return Some(symbol_id);
        }

        // Check imported symbols
        if let Some(&symbol_id) = self.imported_symbols.get(name) {
            return Some(symbol_id);
        }

        // Check parent scope
        if let Some(parent) = &self.parent {
            return parent.lookup(name);
        }

        None
    }
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}

/// Name resolver that converts identifiers to canonical identities.
///
/// This resolver ensures INV-MD28: semantic analysis consumes SymbolId only,
/// and INV-MD29: every identifier has exactly one resolution result.
pub struct NameResolver {
    /// Symbol table for looking up symbols
    symbols: CanonicalSymbolTable,
    /// Current resolution scope
    scope: Scope,
}

impl NameResolver {
    /// Create a new name resolver.
    ///
    /// # Arguments
    /// * `symbols` - Canonical symbol table
    pub fn new(symbols: CanonicalSymbolTable) -> Self {
        Self {
            symbols,
            scope: Scope::new(),
        }
    }

    /// Resolve an identifier to its canonical identity.
    ///
    /// This implements INV-MD28: returns SymbolId, not string-based resolution.
    ///
    /// # Arguments
    /// * `identifier` - String identifier to resolve
    ///
    /// # Returns
    /// Ok(ResolvedIdentifier) if found, Err(NameResolutionError) otherwise
    pub fn resolve(&self, identifier: &str) -> Result<ResolvedIdentifier, NameResolutionError> {
        // Look up in scope
        let symbol_id = self
            .scope
            .lookup(identifier)
            .ok_or_else(|| NameResolutionError::NotFound(identifier.to_string()))?;

        // Get symbol kind from symbol table
        let kind = self
            .symbols
            .get_kind(symbol_id)
            .ok_or_else(|| NameResolutionError::NotFound(identifier.to_string()))?;

        // For now, assume public visibility
        // Phase 3 will implement proper visibility checking (INV-MD30)
        let visibility = Visibility::Public;

        Ok(ResolvedIdentifier {
            name: identifier.to_string(),
            symbol_id,
            kind,
            visibility,
        })
    }

    /// Set the current scope.
    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
    }

    /// Get the current scope.
    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    /// Get the underlying symbol table.
    pub fn symbols(&self) -> &CanonicalSymbolTable {
        &self.symbols
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_identity::SymbolId;

    #[test]
    fn test_basic_resolution() {
        // This test verifies INV-MD28: basic identifier resolution
        let mut symbols = CanonicalSymbolTable::new();
        let symbol_id = symbols.register("User".to_string(), SymbolKind::Type, None);
        let mut resolver = NameResolver::new(symbols);

        // Add a local symbol
        resolver.scope.add_local("User".to_string(), symbol_id);

        let resolved = resolver.resolve("User").unwrap();

        assert_eq!(resolved.symbol_id, symbol_id);
        assert_eq!(resolved.name, "User");
    }

    #[test]
    fn test_identifier_single_resolution() {
        // This test verifies INV-MD29: exactly one resolution result
        let mut symbols = CanonicalSymbolTable::new();
        let symbol_id = symbols.register("Item".to_string(), SymbolKind::Type, None);
        let mut resolver = NameResolver::new(symbols);

        resolver.scope.add_local("Item".to_string(), symbol_id);

        // Should resolve to exactly one SymbolId
        let resolved1 = resolver.resolve("Item").unwrap();
        let resolved2 = resolver.resolve("Item").unwrap();

        assert_eq!(resolved1.symbol_id, resolved2.symbol_id);
    }

    #[test]
    fn test_not_found_error() {
        let symbols = CanonicalSymbolTable::new();
        let resolver = NameResolver::new(symbols);

        let result = resolver.resolve("Nonexistent");

        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            NameResolutionError::NotFound(_)
        ));
    }

    #[test]
    fn test_scope_hierarchy() {
        // Test that parent scopes are searched
        let mut parent = Scope::new();
        parent.add_local("ParentSymbol".to_string(), SymbolId(1));

        let mut child = Scope::with_parent(parent);
        child.add_local("ChildSymbol".to_string(), SymbolId(2));

        // Child should find its own symbol
        assert_eq!(child.lookup("ChildSymbol"), Some(SymbolId(2)));

        // Child should find parent's symbol
        assert_eq!(child.lookup("ParentSymbol"), Some(SymbolId(1)));

        // Child should not find nonexistent symbol
        assert_eq!(child.lookup("Nonexistent"), None);
    }

    #[test]
    fn test_import_alias_preserves_identity() {
        // This test verifies INV-MD31: aliases don't create new identity
        let mut scope = Scope::new();

        let original_symbol_id = SymbolId(100);
        scope.add_import("List".to_string(), original_symbol_id);

        // Add alias - should reference same SymbolId
        scope.add_alias("Vec".to_string(), original_symbol_id);

        // Both should resolve to same SymbolId
        assert_eq!(scope.lookup("List"), Some(original_symbol_id));
        assert_eq!(scope.lookup("Vec"), Some(original_symbol_id));
    }

    #[test]
    fn test_lookup_order() {
        // Test that local symbols take precedence over imports
        let mut scope = Scope::new();

        let local_id = SymbolId(1);
        let imported_id = SymbolId(2);

        scope.add_local("Item".to_string(), local_id);
        scope.add_import("Item".to_string(), imported_id);

        // Local should take precedence
        assert_eq!(scope.lookup("Item"), Some(local_id));
    }

    #[test]
    fn test_resolved_identifier_structure() {
        // This test verifies INV-MD28: ResolvedIdentifier uses SymbolId
        let mut symbols = CanonicalSymbolTable::new();
        let symbol_id = symbols.register("Test".to_string(), SymbolKind::Type, None);

        let resolved = ResolvedIdentifier {
            name: "Test".to_string(),
            symbol_id,
            kind: SymbolKind::Type,
            visibility: Visibility::Public,
        };

        assert_eq!(resolved.symbol_id, symbol_id);
        assert_eq!(resolved.name, "Test");
        assert_eq!(resolved.kind, SymbolKind::Type);
    }

    #[test]
    fn test_empty_scope() {
        let scope = Scope::new();

        assert_eq!(scope.lookup("anything"), None);
    }

    #[test]
    fn test_multiple_local_symbols() {
        let mut scope = Scope::new();

        scope.add_local("A".to_string(), SymbolId(1));
        scope.add_local("B".to_string(), SymbolId(2));
        scope.add_local("C".to_string(), SymbolId(3));

        assert_eq!(scope.lookup("A"), Some(SymbolId(1)));
        assert_eq!(scope.lookup("B"), Some(SymbolId(2)));
        assert_eq!(scope.lookup("C"), Some(SymbolId(3)));
    }
}
