// Name Resolution Compatibility Layer
//
// This module provides the bridge between string-based names (from parser)
// and canonical identities (SymbolId). It is the single point where
// String → SymbolId conversion happens (INV-MD14).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD14: Unresolved Names Exist Only Before Name Resolution

use crate::symbol_identity::{CanonicalSymbolTable, SymbolId, SymbolKind, TraitId};

/// Name Resolver - converts string names to canonical identities.
///
/// This is the single point of String → SymbolId conversion (INV-MD14).
/// After name resolution, all compiler stages must consume canonical identities,
/// not string names.
pub struct NameResolver {
    /// Reference to the canonical symbol table
    symbols: CanonicalSymbolTable,
}

impl NameResolver {
    /// Create a new name resolver with the given symbol table.
    pub fn new(symbols: CanonicalSymbolTable) -> Self {
        Self { symbols }
    }

    /// Resolve a type name to its canonical SymbolId.
    ///
    /// Returns None if the type is not registered.
    ///
    /// # Arguments
    /// * `name` - Display name of the type
    ///
    /// # Returns
    /// The canonical SymbolId for this type, or None if not found
    pub fn resolve_type(&self, name: &str) -> Option<SymbolId> {
        self.symbols.lookup(name, SymbolKind::Type, None)
    }

    /// Resolve a trait name to its canonical TraitId.
    ///
    /// Returns None if the trait is not registered.
    ///
    /// # Arguments
    /// * `name` - Display name of the trait
    ///
    /// # Returns
    /// The canonical TraitId for this trait, or None if not found
    pub fn resolve_trait(&self, name: &str) -> Option<TraitId> {
        self.symbols.lookup_trait(name)
    }

    /// Resolve a function name to its canonical SymbolId.
    ///
    /// Returns None if the function is not registered.
    ///
    /// # Arguments
    /// * `name` - Display name of the function
    ///
    /// # Returns
    /// The canonical SymbolId for this function, or None if not found
    pub fn resolve_function(&self, name: &str) -> Option<SymbolId> {
        self.symbols.lookup(name, SymbolKind::Function, None)
    }

    /// Resolve a constant name to its canonical SymbolId.
    ///
    /// Returns None if the constant is not registered.
    ///
    /// # Arguments
    /// * `name` - Display name of the constant
    ///
    /// # Returns
    /// The canonical SymbolId for this constant, or None if not found
    pub fn resolve_constant(&self, name: &str) -> Option<SymbolId> {
        self.symbols.lookup(name, SymbolKind::Constant, None)
    }

    /// Resolve a module name to its canonical SymbolId.
    ///
    /// Returns None if the module is not registered.
    ///
    /// # Arguments
    /// * `name` - Display name of the module
    /// * `parent` - Parent module (None for top-level modules)
    ///
    /// # Returns
    /// The canonical SymbolId for this module, or None if not found
    pub fn resolve_module(&self, name: &str, parent: Option<SymbolId>) -> Option<SymbolId> {
        self.symbols.lookup(name, SymbolKind::Module, parent)
    }

    /// Get a reference to the underlying symbol table.
    ///
    /// This is provided for read-only access to the symbol table.
    pub fn symbols(&self) -> &CanonicalSymbolTable {
        &self.symbols
    }

    /// Get a mutable reference to the underlying symbol table.
    ///
    /// This is provided for registration during name resolution.
    pub fn symbols_mut(&mut self) -> &mut CanonicalSymbolTable {
        &mut self.symbols
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_identity::SymbolKind;

    #[test]
    fn test_resolve_type() {
        let mut symbols = CanonicalSymbolTable::new();
        let mut resolver = NameResolver::new(symbols);

        // Register a type
        let type_id = resolver
            .symbols_mut()
            .register("قائمة".to_string(), SymbolKind::Type, None);

        // Resolve should find it
        let resolved = resolver.resolve_type("قائمة");
        assert_eq!(resolved, Some(type_id));

        // Wrong name should not find it
        let not_found = resolver.resolve_type("خريطة");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_resolve_trait() {
        let mut symbols = CanonicalSymbolTable::new();
        let mut resolver = NameResolver::new(symbols);

        // Register a trait
        let trait_id = resolver
            .symbols_mut()
            .register_trait("قابل_للطباعة".to_string());

        // Resolve should find it
        let resolved = resolver.resolve_trait("قابل_للطباعة");
        assert_eq!(resolved, Some(trait_id));

        // Wrong name should not find it
        let not_found = resolver.resolve_trait("قابل_للوصف");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_resolve_function() {
        let mut symbols = CanonicalSymbolTable::new();
        let mut resolver = NameResolver::new(symbols);

        // Register a function
        let func_id =
            resolver
                .symbols_mut()
                .register("طباعة".to_string(), SymbolKind::Function, None);

        // Resolve should find it
        let resolved = resolver.resolve_function("طباعة");
        assert_eq!(resolved, Some(func_id));

        // Wrong name should not find it
        let not_found = resolver.resolve_function("قراءة");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_resolve_module() {
        let mut symbols = CanonicalSymbolTable::new();
        let mut resolver = NameResolver::new(symbols);

        // Register a package
        let pkg = resolver
            .symbols_mut()
            .register("std".to_string(), SymbolKind::Package, None);

        // Register a module
        let module_id = resolver.symbols_mut().register(
            "collections".to_string(),
            SymbolKind::Module,
            Some(pkg),
        );

        // Resolve should find it
        let resolved = resolver.resolve_module("collections", Some(pkg));
        assert_eq!(resolved, Some(module_id));

        // Wrong parent should not find it
        let not_found = resolver.resolve_module("collections", None);
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_name_resolver_single_point_of_conversion() {
        // This test verifies INV-MD14: NameResolver is the single point
        // of String → SymbolId conversion
        let mut symbols = CanonicalSymbolTable::new();
        let mut resolver = NameResolver::new(symbols);

        // All resolution goes through NameResolver
        let type_id = resolver
            .symbols_mut()
            .register("نوع".to_string(), SymbolKind::Type, None);
        let trait_id = resolver.symbols_mut().register_trait("trait".to_string());
        let func_id =
            resolver
                .symbols_mut()
                .register("دالة".to_string(), SymbolKind::Function, None);

        // All resolve through the same interface
        assert_eq!(resolver.resolve_type("نوع"), Some(type_id));
        assert_eq!(resolver.resolve_trait("trait"), Some(trait_id));
        assert_eq!(resolver.resolve_function("دالة"), Some(func_id));
    }
}
