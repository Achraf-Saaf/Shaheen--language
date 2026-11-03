// Visibility Checker - Independent Visibility Verification
//
// This module provides visibility checking that operates on SymbolId only (INV-MD32).
// It never creates or modifies symbol identity - it only accepts or denies access.
//
// Related:
// - INV-MD30: Visibility Is Checked After Identity Resolution
// - INV-MD32: Visibility Checks Never Create or Modify Symbol Identity

use crate::module_identity::ModuleId;
use crate::symbol_identity::{CanonicalSymbolTable, SymbolId};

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

/// Visibility metadata for a symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibilityInfo {
    /// Visibility level
    pub visibility: Visibility,
    /// Module that defines this symbol
    pub defining_module: ModuleId,
}

/// Error types for visibility checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisibilityError {
    /// Symbol exists but visibility denied
    VisibilityDenied(SymbolId),
    /// Symbol not found (identity error, not visibility error)
    NotFound(SymbolId),
}

impl std::fmt::Display for VisibilityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VisibilityError::VisibilityDenied(id) => write!(f, "Symbol {:?} visibility denied", id),
            VisibilityError::NotFound(id) => write!(f, "Symbol {:?} not found", id),
        }
    }
}

impl std::error::Error for VisibilityError {}

/// Visibility checker that verifies access permissions.
///
/// This checker operates on SymbolId only (INV-MD32) and never creates
/// or modifies symbol identity. It only accepts or denies access.
pub struct VisibilityChecker {
    /// Symbol table for looking up symbols
    symbols: CanonicalSymbolTable,
    /// Visibility metadata for symbols
    visibility_info: HashMap<SymbolId, VisibilityInfo>,
}

use std::collections::HashMap;

impl VisibilityChecker {
    /// Create a new visibility checker.
    ///
    /// # Arguments
    /// * `symbols` - Canonical symbol table
    pub fn new(symbols: CanonicalSymbolTable) -> Self {
        Self {
            symbols,
            visibility_info: HashMap::new(),
        }
    }

    /// Register visibility for a symbol.
    ///
    /// This does not create identity - it only stores visibility metadata
    /// for an existing SymbolId (INV-MD32).
    ///
    /// # Arguments
    /// * `symbol_id` - Existing symbol identifier
    /// * `visibility` - Visibility level
    /// * `defining_module` - Module that defines this symbol
    pub fn register_visibility(
        &mut self,
        symbol_id: SymbolId,
        visibility: Visibility,
        defining_module: ModuleId,
    ) {
        self.visibility_info.insert(
            symbol_id,
            VisibilityInfo {
                visibility,
                defining_module,
            },
        );
    }

    /// Check if access to a symbol is allowed from a given module.
    ///
    /// This implements INV-MD30: visibility checked after identity resolution.
    /// This implements INV-MD32: never creates or modifies symbol identity.
    ///
    /// # Arguments
    /// * `symbol_id` - Symbol to check access for
    /// * `from_module` - Module requesting access
    ///
    /// # Returns
    /// Ok(()) if access allowed, Err(VisibilityError) otherwise
    pub fn check_access(
        &self,
        symbol_id: SymbolId,
        from_module: ModuleId,
    ) -> Result<(), VisibilityError> {
        // Get visibility info
        let info = self
            .visibility_info
            .get(&symbol_id)
            .ok_or_else(|| VisibilityError::NotFound(symbol_id))?;

        // Check visibility rules
        match info.visibility {
            Visibility::Public => {
                // Public symbols are accessible from anywhere
                Ok(())
            }
            Visibility::PackageVisible => {
                // Package-visible symbols are accessible within same package
                // For now, assume same package if same module (simplified)
                if info.defining_module == from_module {
                    Ok(())
                } else {
                    Err(VisibilityError::VisibilityDenied(symbol_id))
                }
            }
            Visibility::ModulePrivate => {
                // Module-private symbols are accessible within defining module
                if info.defining_module == from_module {
                    Ok(())
                } else {
                    Err(VisibilityError::VisibilityDenied(symbol_id))
                }
            }
            Visibility::Private => {
                // Private symbols are accessible only within defining module
                if info.defining_module == from_module {
                    Ok(())
                } else {
                    Err(VisibilityError::VisibilityDenied(symbol_id))
                }
            }
        }
    }

    /// Get visibility info for a symbol.
    ///
    /// Returns None if symbol has no visibility info registered.
    pub fn get_visibility(&self, symbol_id: SymbolId) -> Option<&VisibilityInfo> {
        self.visibility_info.get(&symbol_id)
    }

    /// Get the underlying symbol table.
    pub fn symbols(&self) -> &CanonicalSymbolTable {
        &self.symbols
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_identity::ModuleId;
    use crate::symbol_identity::SymbolId;

    fn create_test_module_id(id: u32) -> ModuleId {
        ModuleId(SymbolId(id))
    }

    #[test]
    fn test_public_visibility() {
        // This test verifies public symbols are accessible from anywhere
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);
        let requesting_module = create_test_module_id(2);

        checker.register_visibility(symbol_id, Visibility::Public, defining_module);

        // Public should be accessible from different module
        let result = checker.check_access(symbol_id, requesting_module);
        assert!(result.is_ok());
    }

    #[test]
    fn test_private_visibility_denied() {
        // This test verifies private symbols are not accessible from other modules
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);
        let requesting_module = create_test_module_id(2);

        checker.register_visibility(symbol_id, Visibility::Private, defining_module);

        // Private should not be accessible from different module
        let result = checker.check_access(symbol_id, requesting_module);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            VisibilityError::VisibilityDenied(_)
        ));
    }

    #[test]
    fn test_private_visibility_allowed_same_module() {
        // This test verifies private symbols are accessible within defining module
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);

        checker.register_visibility(symbol_id, Visibility::Private, defining_module);

        // Private should be accessible from same module
        let result = checker.check_access(symbol_id, defining_module);
        assert!(result.is_ok());
    }

    #[test]
    fn test_module_private_visibility() {
        // This test verifies module-private visibility
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);
        let requesting_module = create_test_module_id(2);

        checker.register_visibility(symbol_id, Visibility::ModulePrivate, defining_module);

        // Module-private should not be accessible from different module
        let result = checker.check_access(symbol_id, requesting_module);
        assert!(result.is_err());
    }

    #[test]
    fn test_visibility_no_identity_creation() {
        // This test verifies INV-MD32: visibility doesn't create identity
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);

        // Register visibility for existing symbol
        checker.register_visibility(symbol_id, Visibility::Public, defining_module);

        // Symbol table should not have new symbols created
        assert_eq!(checker.symbols().len(), 0);

        // Visibility info should exist for the registered symbol
        assert!(checker.get_visibility(symbol_id).is_some());
    }

    #[test]
    fn test_not_found_error() {
        // This test verifies NotFoundError for non-existent symbols
        let symbols = CanonicalSymbolTable::new();
        let checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(999);
        let requesting_module = create_test_module_id(1);

        // Should return NotFound, not VisibilityDenied
        let result = checker.check_access(symbol_id, requesting_module);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), VisibilityError::NotFound(_)));
    }

    #[test]
    fn test_visibility_info_retrieval() {
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);

        checker.register_visibility(symbol_id, Visibility::Public, defining_module);

        let info = checker.get_visibility(symbol_id);
        assert!(info.is_some());
        assert_eq!(info.unwrap().visibility, Visibility::Public);
        assert_eq!(info.unwrap().defining_module, defining_module);
    }

    #[test]
    fn test_package_visible_visibility() {
        // This test verifies package-visible visibility
        let symbols = CanonicalSymbolTable::new();
        let mut checker = VisibilityChecker::new(symbols);

        let symbol_id = SymbolId(42);
        let defining_module = create_test_module_id(1);
        let requesting_module = create_test_module_id(2);

        checker.register_visibility(symbol_id, Visibility::PackageVisible, defining_module);

        // Package-visible should not be accessible from different module (simplified)
        let result = checker.check_access(symbol_id, requesting_module);
        assert!(result.is_err());
    }
}
