// Module Identity System
//
// This module provides canonical module identity based on SymbolId (ADR-024).
// ModuleId is a typed view over SymbolId, not a separate identity owner.
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD21: Module Identity Is Independent From File Layout

use crate::symbol_identity::{CanonicalSymbolTable, SymbolId, SymbolKind};

/// ModuleId - typed view over SymbolId (INV-MD21).
///
/// ModuleId does not own identity; it is a wrapper around SymbolId
/// allocated by CanonicalSymbolTable (ADR-024).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModuleId(pub SymbolId);

impl ModuleId {
    /// Convert ModuleId to underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Convert SymbolId to ModuleId.
    ///
    /// # Safety
    /// Caller must ensure SymbolId represents a module.
    pub fn from_symbol_id(symbol_id: SymbolId) -> Self {
        Self(symbol_id)
    }
}

/// PackageId - typed view over SymbolId for packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PackageId(pub SymbolId);

impl PackageId {
    /// Convert PackageId to underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Convert SymbolId to PackageId.
    ///
    /// # Safety
    /// Caller must ensure SymbolId represents a package.
    pub fn from_symbol_id(symbol_id: SymbolId) -> Self {
        Self(symbol_id)
    }
}

/// Module entry metadata.
///
/// Note: name is for diagnostics only. The canonical identity is ModuleId (INV-MD21).
#[derive(Clone, Debug)]
pub struct ModuleEntry {
    /// Canonical module identifier
    pub id: ModuleId,
    /// Package containing this module
    pub package_id: PackageId,
    /// Module name (for diagnostics only)
    pub name: String,
}

impl CanonicalSymbolTable {
    /// Register a package.
    ///
    /// Returns the PackageId for the package name.
    ///
    /// # Arguments
    /// * `name` - Package name
    ///
    /// # Returns
    /// The PackageId
    pub fn register_package(&mut self, name: String) -> PackageId {
        let symbol_id = self.register(name, SymbolKind::Package, None);
        PackageId::from_symbol_id(symbol_id)
    }

    /// Look up a package by name.
    ///
    /// # Arguments
    /// * `name` - Package name
    ///
    /// # Returns
    /// The PackageId if found, None otherwise
    pub fn lookup_package(&self, name: &str) -> Option<PackageId> {
        self.lookup(name, SymbolKind::Package, None)
            .map(PackageId::from_symbol_id)
    }

    /// Register a module within a package.
    ///
    /// Returns the ModuleId for the module name.
    ///
    /// # Arguments
    /// * `package_id` - Package containing the module
    /// * `name` - Module name
    ///
    /// # Returns
    /// The ModuleId
    pub fn register_module(&mut self, package_id: PackageId, name: String) -> ModuleId {
        let symbol_id = self.register(name, SymbolKind::Module, Some(package_id.to_symbol_id()));
        ModuleId::from_symbol_id(symbol_id)
    }

    /// Look up a module by name within a package.
    ///
    /// # Arguments
    /// * `package_id` - Package containing the module
    /// * `name` - Module name
    ///
    /// # Returns
    /// The ModuleId if found, None otherwise
    pub fn lookup_module(&self, package_id: PackageId, name: &str) -> Option<ModuleId> {
        self.lookup(name, SymbolKind::Module, Some(package_id.to_symbol_id()))
            .map(ModuleId::from_symbol_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_module_identity_uniqueness() {
        // This test verifies INV-MD9: same registration → same ModuleId
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());
        let module_id1 = table.register_module(package_id, "collections".to_string());
        let module_id2 = table.register_module(package_id, "collections".to_string());

        // Should return same ModuleId
        assert_eq!(module_id1, module_id2);
    }

    #[test]
    fn test_package_isolation() {
        // This test verifies that different packages produce different ModuleIds
        let mut table = CanonicalSymbolTable::new();

        let pkg_a = table.register_package("packageA".to_string());
        let pkg_b = table.register_package("packageB".to_string());

        // Register same module name in different packages
        let module_a = table.register_module(pkg_a, "collections".to_string());
        let module_b = table.register_module(pkg_b, "collections".to_string());

        // Should have different ModuleIds (different parent)
        assert_ne!(module_a, module_b);
    }

    #[test]
    fn test_file_independence() {
        // This test verifies INV-MD21: file rename doesn't change ModuleId
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());

        // Register module (simulating src/math.sha)
        let module_id_before = table.register_module(package_id, "math".to_string());

        // Simulate file rename: src/math.sha → src/numbers/math.sha
        // Module identity should remain the same
        let module_id_after = table.register_module(package_id, "math".to_string());

        assert_eq!(module_id_before, module_id_after);
    }

    #[test]
    fn test_module_id_wrapper_safety() {
        // This test verifies that ModuleId is a view over SymbolId, not a separate identity
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());
        let module_id = table.register_module(package_id, "collections".to_string());
        let symbol_id = module_id.to_symbol_id();

        // ModuleId wraps SymbolId
        assert_eq!(module_id, ModuleId::from_symbol_id(symbol_id));

        // SymbolId can be converted back
        assert_eq!(
            symbol_id,
            ModuleId::from_symbol_id(symbol_id).to_symbol_id()
        );
    }

    #[test]
    fn test_deterministic_allocation() {
        // This test verifies that registration order produces deterministic IDs
        let mut table1 = CanonicalSymbolTable::new();
        let mut table2 = CanonicalSymbolTable::new();

        let pkg1 = table1.register_package("std".to_string());
        let pkg2 = table2.register_package("std".to_string());

        // Register modules in same order
        let mod_a1 = table1.register_module(pkg1, "collections".to_string());
        let mod_b1 = table1.register_module(pkg1, "io".to_string());
        let mod_c1 = table1.register_module(pkg1, "math".to_string());

        let mod_a2 = table2.register_module(pkg2, "collections".to_string());
        let mod_b2 = table2.register_module(pkg2, "io".to_string());
        let mod_c2 = table2.register_module(pkg2, "math".to_string());

        // Should produce same ModuleIds
        assert_eq!(mod_a1, mod_a2);
        assert_eq!(mod_b1, mod_b2);
        assert_eq!(mod_c1, mod_c2);
    }

    #[test]
    fn test_package_lookup() {
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());

        // Lookup should find the package
        let found = table.lookup_package("std");
        assert_eq!(found, Some(package_id));

        // Wrong name should not find it
        let not_found = table.lookup_package("nonexistent");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_module_lookup() {
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());
        let module_id = table.register_module(package_id, "collections".to_string());

        // Lookup should find the module
        let found = table.lookup_module(package_id, "collections");
        assert_eq!(found, Some(module_id));

        // Wrong name should not find it
        let not_found = table.lookup_module(package_id, "nonexistent");
        assert_eq!(not_found, None);

        // Wrong package should not find it
        let other_pkg = table.register_package("other".to_string());
        let not_found_pkg = table.lookup_module(other_pkg, "collections");
        assert_eq!(not_found_pkg, None);
    }

    #[test]
    fn test_module_entry_creation() {
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());
        let module_id = table.register_module(package_id, "collections".to_string());

        let entry = ModuleEntry {
            id: module_id,
            package_id,
            name: "collections".to_string(),
        };

        assert_eq!(entry.id, module_id);
        assert_eq!(entry.package_id, package_id);
        assert_eq!(entry.name, "collections");
    }

    #[test]
    fn test_multiple_modules_in_package() {
        let mut table = CanonicalSymbolTable::new();

        let package_id = table.register_package("std".to_string());

        // Register multiple modules
        let mod1 = table.register_module(package_id, "collections".to_string());
        let mod2 = table.register_module(package_id, "io".to_string());
        let mod3 = table.register_module(package_id, "math".to_string());

        // All should have different ModuleIds
        assert_ne!(mod1, mod2);
        assert_ne!(mod2, mod3);
        assert_ne!(mod1, mod3);
    }
}
