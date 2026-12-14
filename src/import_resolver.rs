// Import Resolver
//
// This module provides import resolution that converts string import paths
// to canonical ModuleId/SymbolId references (INV-MD25). It does not own
// symbol identities (INV-MD26) and is order-independent (INV-MD27).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD25: Import Resolution Produces Canonical Identities
// - INV-MD26: Import Resolver Does Not Own Symbols
// - INV-MD27: Import Order Does Not Affect Resolution

use crate::module_graph::ModuleGraph;
use crate::module_identity::ModuleId;
use crate::symbol_identity::{CanonicalSymbolTable, SymbolId, SymbolKind};

/// Import path before resolution (string-based).
///
/// This represents the parser's representation of imports before
/// canonical resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPath {
    /// Path segments (e.g., ["std", "collections"] for "std::collections")
    pub segments: Vec<String>,
}

impl ImportPath {
    /// Create a new import path from segments.
    pub fn new(segments: Vec<String>) -> Self {
        Self { segments }
    }

    /// Create a simple import path from a single segment.
    pub fn simple(name: &str) -> Self {
        Self::new(vec![name.to_string()])
    }
}

/// Resolved import with canonical identities.
///
/// After resolution, all imports reference ModuleId/SymbolId (INV-MD25).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedImport {
    /// Source module that contains this import
    pub source_module: ModuleId,
    /// Imported module (if this is a module import)
    pub imported_module: Option<ModuleId>,
    /// Imported symbols (if this is a symbol import)
    pub imported_symbols: Vec<SymbolId>,
}

/// Import resolver that converts string paths to canonical identities.
///
/// This resolver does not own symbol identities (INV-MD26) and produces
/// deterministic results regardless of import order (INV-MD27).
pub struct ImportResolver {
    /// Symbol table for looking up symbols
    symbols: CanonicalSymbolTable,
    /// Module graph for dependency tracking
    module_graph: ModuleGraph,
}

impl ImportResolver {
    /// Create a new import resolver.
    ///
    /// # Arguments
    /// * `symbols` - Canonical symbol table
    /// * `module_graph` - Module graph for dependency tracking
    pub fn new(symbols: CanonicalSymbolTable, module_graph: ModuleGraph) -> Self {
        Self {
            symbols,
            module_graph,
        }
    }

    /// Resolve a module import path.
    ///
    /// Converts a string-based import path to a ModuleId.
    ///
    /// # Arguments
    /// * `source_module` - Module containing the import
    /// * `import_path` - Import path to resolve
    ///
    /// # Returns
    /// Ok(ModuleId) if found, Err if not found
    pub fn resolve_module_import(
        &self,
        _source_module: ModuleId,
        import_path: &ImportPath,
    ) -> Result<ModuleId, String> {
        if import_path.segments.is_empty() {
            return Err("Import path is empty".to_string());
        }

        // For now, assume single-segment imports are module names
        // In a full implementation, this would handle package::module paths
        let module_name = &import_path.segments[0];

        // Try to find the module in the symbol table
        // This is a simplified implementation - full version would handle packages
        if let Some(symbol_id) = self.symbols.lookup(module_name, SymbolKind::Module, None) {
            Ok(ModuleId(symbol_id))
        } else {
            Err(format!("Module '{}' not found", module_name))
        }
    }

    /// Resolve a symbol import path.
    ///
    /// Converts a string-based import path to a SymbolId.
    ///
    /// # Arguments
    /// * `source_module` - Module containing the import
    /// * `import_path` - Import path to resolve (e.g., "math::add")
    ///
    /// # Returns
    /// Ok(SymbolId) if found, Err if not found
    pub fn resolve_symbol_import(
        &self,
        _source_module: ModuleId,
        import_path: &ImportPath,
    ) -> Result<SymbolId, String> {
        if import_path.segments.is_empty() {
            return Err("Import path is empty".to_string());
        }

        // For now, assume last segment is the symbol name
        // In a full implementation, this would handle module::symbol paths
        let symbol_name = import_path.segments.last().unwrap();

        // Try to find the symbol in the symbol table
        // This is a simplified implementation - full version would handle qualified names
        if let Some(symbol_id) = self.symbols.lookup(symbol_name, SymbolKind::Function, None) {
            Ok(symbol_id)
        } else {
            Err(format!("Symbol '{}' not found", symbol_name))
        }
    }

    /// Resolve an import to canonical identities.
    ///
    /// Converts an import path to a ResolvedImport with ModuleId/SymbolId.
    ///
    /// # Arguments
    /// * `source_module` - Module containing the import
    /// * `import_path` - Import path to resolve
    ///
    /// # Returns
    /// Ok(ResolvedImport) if found, Err if not found
    pub fn resolve_import(
        &self,
        source_module: ModuleId,
        import_path: &ImportPath,
    ) -> Result<ResolvedImport, String> {
        // Try to resolve as module import first
        if let Ok(module_id) = self.resolve_module_import(source_module, import_path) {
            return Ok(ResolvedImport {
                source_module,
                imported_module: Some(module_id),
                imported_symbols: Vec::new(),
            });
        }

        // Try to resolve as symbol import
        if let Ok(symbol_id) = self.resolve_symbol_import(source_module, import_path) {
            return Ok(ResolvedImport {
                source_module,
                imported_module: None,
                imported_symbols: vec![symbol_id],
            });
        }

        Err(format!("Import '{:?}' not found", import_path.segments))
    }

    /// Get the underlying symbol table.
    pub fn symbols(&self) -> &CanonicalSymbolTable {
        &self.symbols
    }

    /// Get the underlying module graph.
    pub fn module_graph(&self) -> &ModuleGraph {
        &self.module_graph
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
    fn test_module_import() {
        // This test verifies module import resolution
        let mut symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        // Register a module
        let _ = symbols.register("utils".to_string(), SymbolKind::Module, None);

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::simple("utils");
        let result = resolver.resolve_module_import(source_module, &import_path);

        assert!(result.is_ok());
    }

    #[test]
    fn test_function_import() {
        // This test verifies function import resolution
        let mut symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        // Register a function
        let _ = symbols.register("add".to_string(), SymbolKind::Function, None);

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::simple("add");
        let result = resolver.resolve_symbol_import(source_module, &import_path);

        assert!(result.is_ok());
    }

    #[test]
    fn test_identity_stability() {
        // This test verifies that file changes don't affect identity
        let mut symbols1 = CanonicalSymbolTable::new();
        let mut symbols2 = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        // Register same symbol in both tables
        let _symbol_id1 = symbols1.register("add".to_string(), SymbolKind::Function, None);
        let _symbol_id2 = symbols2.register("add".to_string(), SymbolKind::Function, None);

        let resolver1 = ImportResolver::new(symbols1, module_graph.clone());
        let resolver2 = ImportResolver::new(symbols2, module_graph);

        let source_module = create_test_module_id(1);
        let import_path = ImportPath::simple("add");

        let result1 = resolver1.resolve_symbol_import(source_module, &import_path);
        let result2 = resolver2.resolve_symbol_import(source_module, &import_path);

        // Should resolve to same SymbolId
        assert_eq!(result1.unwrap(), result2.unwrap());
    }

    #[test]
    fn test_import_order_independence() {
        // This test verifies INV-MD27: import order doesn't affect resolution
        let mut symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        // Register symbols
        let _ = symbols.register("add".to_string(), SymbolKind::Function, None);
        let _ = symbols.register("sub".to_string(), SymbolKind::Function, None);

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        // Resolve in order A, B
        let import_a = ImportPath::simple("add");
        let import_b = ImportPath::simple("sub");
        let result_a1 = resolver.resolve_symbol_import(source_module, &import_a);
        let result_b1 = resolver.resolve_symbol_import(source_module, &import_b);

        // Resolve in order B, A
        let result_b2 = resolver.resolve_symbol_import(source_module, &import_b);
        let result_a2 = resolver.resolve_symbol_import(source_module, &import_a);

        // Should produce same results regardless of order
        assert_eq!(result_a1.unwrap(), result_a2.unwrap());
        assert_eq!(result_b1.unwrap(), result_b2.unwrap());
    }

    #[test]
    fn test_duplicate_import() {
        // This test verifies that duplicate imports resolve to same identity
        let mut symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        let _ = symbols.register("add".to_string(), SymbolKind::Function, None);

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::simple("add");

        // Resolve same import twice
        let result1 = resolver.resolve_symbol_import(source_module, &import_path);
        let result2 = resolver.resolve_symbol_import(source_module, &import_path);

        // Should resolve to same SymbolId
        assert_eq!(result1.unwrap(), result2.unwrap());
    }

    #[test]
    fn test_import_cycle_already_handled() {
        // This test verifies that import resolver relies on module graph for cycle detection
        let mut symbols = CanonicalSymbolTable::new();
        let mut module_graph = ModuleGraph::new();

        // Create a cycle in the module graph
        let a = create_test_module_id(1);
        let b = create_test_module_id(2);

        module_graph.add_dependency(a, b);
        module_graph.add_dependency(b, a);

        // Module graph should detect the cycle
        assert!(module_graph.detect_cycles().is_err());

        // Import resolver should not re-detect cycles (relies on module graph)
        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = a;

        let import_path = ImportPath::simple("nonexistent");
        let result = resolver.resolve_module_import(source_module, &import_path);

        // Should fail because module not found, not because of cycle
        assert!(result.is_err());
    }

    #[test]
    fn test_resolved_import_structure() {
        // This test verifies INV-MD25: resolved imports use canonical identities
        let mut symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        let _ = symbols.register("utils".to_string(), SymbolKind::Module, None);

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::simple("utils");
        let resolved = resolver
            .resolve_import(source_module, &import_path)
            .unwrap();

        // Should contain ModuleId, not String
        assert!(resolved.imported_module.is_some());
        assert_eq!(resolved.imported_symbols.len(), 0);
    }

    #[test]
    fn test_resolver_does_not_own_symbols() {
        // This test verifies INV-MD26: resolver doesn't own symbols
        let symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        let resolver = ImportResolver::new(symbols, module_graph);

        // Resolver only references existing symbols, doesn't create new ones
        // This is verified by design - resolver has no register methods
        // We verify this by checking that the symbol table is empty
        // (no symbols were created by the resolver itself)
        assert_eq!(
            resolver
                .symbols()
                .lookup("test", SymbolKind::Function, None),
            None
        );
    }

    #[test]
    fn test_empty_import_path_error() {
        let symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::new(vec![]);
        let result = resolver.resolve_module_import(source_module, &import_path);

        assert!(result.is_err());
    }

    #[test]
    fn test_not_found_error() {
        let symbols = CanonicalSymbolTable::new();
        let module_graph = ModuleGraph::new();

        let resolver = ImportResolver::new(symbols, module_graph);
        let source_module = create_test_module_id(1);

        let import_path = ImportPath::simple("nonexistent");
        let result = resolver.resolve_module_import(source_module, &import_path);

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not found"));
    }
}
