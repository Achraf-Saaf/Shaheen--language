// Canonical Symbol Identity System
//
// This module implements the canonical identity architecture for the Shahin compiler.
// It provides the foundation for identity-based compilation (AP-01), where all
// compiler stages after Name Resolution operate on canonical IDs rather than
// text-based names.
//
// Related:
// - ADR-023: Canonical Identity Architecture
// - INV-MD9: Every semantic entity has one canonical identity
// - INV-MD10: Registries never own identity

use std::cell::RefCell;
use std::collections::HashMap;

/// Canonical symbol identifier - unique within a compilation session.
///
/// SymbolId is the sole owner of semantic identity (ADR-024). All specialized
/// IDs (TraitId, TypeId, FunctionId) are newtype wrappers (views) over SymbolId.
/// This ensures unified identity across all compiler stages.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SymbolId(pub u32);

/// Trait identifier - a typed view over SymbolId.
///
/// TraitId is a newtype wrapper around SymbolId (ADR-024). It does not own
/// identity - SymbolId is the sole owner. TraitId provides type safety for
/// trait-specific operations.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TraitId(pub SymbolId);

impl TraitId {
    /// Extract the underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Create a TraitId from a SymbolId.
    pub fn from_symbol_id(id: SymbolId) -> Self {
        TraitId(id)
    }
}

/// Function identifier - a typed view over SymbolId.
///
/// FunctionId is a newtype wrapper around SymbolId (ADR-024). It does not own
/// identity - SymbolId is the sole owner. FunctionId provides type safety for
/// function-specific operations.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunctionId(pub SymbolId);

impl FunctionId {
    /// Extract the underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Create a FunctionId from a SymbolId.
    pub fn from_symbol_id(id: SymbolId) -> Self {
        FunctionId(id)
    }
}

/// Constant identifier - a typed view over SymbolId.
///
/// ConstantId is a newtype wrapper around SymbolId (ADR-024). It does not own
/// identity - SymbolId is the sole owner. ConstantId provides type safety for
/// constant-specific operations.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConstantId(pub SymbolId);

impl ConstantId {
    /// Extract the underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Create a ConstantId from a SymbolId.
    pub fn from_symbol_id(id: SymbolId) -> Self {
        ConstantId(id)
    }
}

/// Type identifier - a typed view over SymbolId.
///
/// TypeId is a newtype wrapper around SymbolId (ADR-024). It does not own
/// identity - SymbolId is the sole owner. TypeId provides type safety for
/// type-specific operations.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeId(pub SymbolId);

impl TypeId {
    /// Extract the underlying SymbolId.
    pub fn to_symbol_id(self) -> SymbolId {
        self.0
    }

    /// Create a TypeId from a SymbolId.
    pub fn from_symbol_id(id: SymbolId) -> Self {
        TypeId(id)
    }
}

/// Module identifier - represents a module within a package.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModuleId(pub u32);

/// Package identifier - represents a package in the workspace.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackageId(pub u32);

/// Stable symbol hash - persistent identity across compilation sessions.
///
/// This is reserved for future use (incremental compilation, caching).
/// Currently a placeholder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StableSymbolHash(pub u64);

/// The kind of semantic entity a symbol represents.
///
/// This unified enum allows all entity types (types, traits, functions, etc.)
/// to share the same identity model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// Type definition (struct, enum, etc.)
    Type,
    /// Trait definition
    Trait,
    /// Function or method
    Function,
    /// Constant value
    Constant,
    /// Module (namespace)
    Module,
    /// Package (top-level unit)
    Package,
}

/// A canonical symbol entry in the symbol table.
///
/// Each semantic entity has exactly one SymbolEntry (INV-MD9).
#[derive(Clone, Debug)]
pub struct SymbolEntry {
    /// Canonical identifier for this symbol
    pub id: SymbolId,
    /// Display name (user-visible, e.g., "قائمة")
    pub name: String,
    /// Kind of semantic entity
    pub kind: SymbolKind,
    /// Parent symbol (e.g., module containing a type)
    pub parent: Option<SymbolId>,
}

/// Lookup key for canonical symbols.
///
/// Combines parent, name, and kind to ensure unique identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SymbolKey {
    parent: Option<SymbolId>,
    name: String,
    kind: SymbolKind,
}

/// Canonical Symbol Table - the single source of truth for semantic identity.
///
/// This table owns all symbol identities (INV-MD10). Registries are views
/// over this table, not owners of identity.
///
/// Responsibilities:
/// - Create exactly one SymbolId per semantic entity (INV-MD9)
/// - Provide deterministic lookup by (parent, name, kind)
/// - Maintain parent-child relationships (Package → Module → Symbol)
pub struct CanonicalSymbolTable {
    /// All symbol entries
    /// Wrapped in RefCell to allow mutation through &self
    symbols: RefCell<Vec<SymbolEntry>>,
    /// Lookup map for fast resolution
    /// Wrapped in RefCell to allow mutation through &self
    lookup: RefCell<HashMap<SymbolKey, SymbolId>>,
    /// Next available SymbolId
    /// Wrapped in RefCell to allow mutation through &self
    next_id: RefCell<u32>,
}

impl CanonicalSymbolTable {
    /// Create a new empty canonical symbol table.
    pub fn new() -> Self {
        Self {
            symbols: RefCell::new(Vec::new()),
            lookup: RefCell::new(HashMap::new()),
            next_id: RefCell::new(0),
        }
    }

    /// Register a new symbol in the canonical table.
    ///
    /// Returns the existing SymbolId if this (parent, name, kind) is already
    /// registered, or creates a new one. This ensures INV-MD9: every semantic
    /// entity has exactly one canonical identity.
    ///
    /// # Arguments
    /// * `name` - Display name of the symbol
    /// * `kind` - Kind of semantic entity
    /// * `parent` - Parent symbol (None for top-level packages)
    ///
    /// # Returns
    /// The canonical SymbolId for this symbol
    pub fn register(&self, name: String, kind: SymbolKind, parent: Option<SymbolId>) -> SymbolId {
        let key = SymbolKey {
            parent,
            name: name.clone(),
            kind: kind.clone(),
        };

        // Return existing ID if already registered (INV-MD9)
        if let Some(&existing_id) = self.lookup.borrow().get(&key) {
            return existing_id;
        }

        // Allocate new SymbolId
        let mut next_id = self.next_id.borrow_mut();
        let id = SymbolId(*next_id);
        *next_id += 1;

        // Create symbol entry
        let entry = SymbolEntry {
            id,
            name,
            kind,
            parent,
        };

        // Store in table and lookup map
        self.symbols.borrow_mut().push(entry);
        self.lookup.borrow_mut().insert(key, id);

        id
    }

    /// Get the display name for a TypeId (if available).
    /// This is a transitional method for Phase 4.4B.1.
    /// TODO: Remove this once arena_to_mir uses TypeId directly.
    pub fn get_type_name(&self, type_id: TypeId) -> Option<String> {
        let symbol_id = type_id.to_symbol_id();
        if let Some(entry) = self.symbols.borrow().get(symbol_id.0 as usize) {
            if entry.kind == SymbolKind::Type {
                Some(entry.name.clone())
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Get the display name for a FunctionId (if available).
    /// This is a transitional method for Phase 4.4B.1.
    /// TODO: Remove this once arena_to_mir uses FunctionId directly.
    pub fn get_function_name(&self, function_id: FunctionId) -> Option<String> {
        let symbol_id = function_id.to_symbol_id();
        if let Some(entry) = self.symbols.borrow().get(symbol_id.0 as usize) {
            if entry.kind == SymbolKind::Function {
                Some(entry.name.clone())
            } else {
                None
            }
        } else {
            None
        }
    }

    /// I11.0.5 Phase 4.4B.2.1: Lookup TraitId by name (transitional).
    /// This enables migration from String-based trait resolution to TraitId-based.
    /// TODO: Remove this once all trait resolution uses TraitId directly.
    pub fn lookup_trait_by_name(&self, name: &str) -> Option<TraitId> {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Trait,
        };
        if let Some(symbol_id) = self.lookup.borrow().get(&key) {
            Some(TraitId::from_symbol_id(*symbol_id))
        } else {
            None
        }
    }

    /// Register a new trait in the canonical table.
    ///
    /// Returns the existing TraitId if this trait name is already registered,
    /// or creates a new one. Traits are always registered at the top level
    /// (no parent) for now.
    ///
    /// Per ADR-024, TraitId is a view over SymbolId - the SymbolId is the
    /// sole owner of identity.
    ///
    /// # Arguments
    /// * `name` - Display name of the trait
    ///
    /// # Returns
    /// The canonical TraitId for this trait (view over SymbolId)
    pub fn register_trait(&self, name: String) -> TraitId {
        let key = SymbolKey {
            parent: None,
            name: name.clone(),
            kind: SymbolKind::Trait,
        };

        // Return existing ID if already registered
        if let Some(&existing_symbol_id) = self.lookup.borrow().get(&key) {
            return TraitId::from_symbol_id(existing_symbol_id);
        }

        // Register as a symbol (SymbolId is the sole owner)
        let symbol_id = self.register(name, SymbolKind::Trait, None);

        // Return TraitId as a view over SymbolId
        TraitId::from_symbol_id(symbol_id)
    }

    /// Look up a trait by name.
    ///
    /// Returns None if the trait is not registered.
    pub fn lookup_trait(&self, name: &str) -> Option<TraitId> {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Trait,
        };
        self.lookup
            .borrow()
            .get(&key)
            .map(|&symbol_id| TraitId::from_symbol_id(symbol_id))
    }

    /// Register a function in the canonical table.
    ///
    /// Returns the existing FunctionId if this function name is already registered,
    /// or creates a new one. Functions are registered at the top level (no parent)
    /// for now. Per ADR-024, FunctionId is a view over SymbolId - the SymbolId is the
    /// sole owner of identity.
    ///
    /// # Arguments
    /// * `name` - Display name of the function
    ///
    /// # Returns
    /// The canonical FunctionId for this function (view over SymbolId)
    pub fn register_function(&self, name: String) -> FunctionId {
        let key = SymbolKey {
            parent: None,
            name: name.clone(),
            kind: SymbolKind::Function,
        };

        // Return existing ID if already registered
        if let Some(&existing_symbol_id) = self.lookup.borrow().get(&key) {
            return FunctionId::from_symbol_id(existing_symbol_id);
        }

        // Register as a symbol (SymbolId is the sole owner)
        let symbol_id = self.register(name, SymbolKind::Function, None);

        // Return FunctionId as a view over SymbolId
        FunctionId::from_symbol_id(symbol_id)
    }

    /// Look up a function by name.
    ///
    /// Returns None if the function is not registered.
    pub fn lookup_function(&self, name: &str) -> Option<FunctionId> {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Function,
        };
        self.lookup
            .borrow()
            .get(&key)
            .map(|&symbol_id| FunctionId::from_symbol_id(symbol_id))
    }

    /// Look up a type by name.
    ///
    /// Returns None if the type is not registered.
    pub fn lookup_type(&self, name: &str) -> Option<TypeId> {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Type,
        };
        self.lookup
            .borrow()
            .get(&key)
            .map(|&symbol_id| TypeId::from_symbol_id(symbol_id))
    }

    /// Register a constant in the canonical table.
    ///
    /// Returns the existing ConstantId if this constant name is already
    /// registered, or creates a new one. Constants are registered at the
    /// top level (no parent) for now. Per ADR-024, ConstantId is a view over
    /// SymbolId - the SymbolId is the sole owner of identity.
    ///
    /// Note: the Shahin language currently has no top-level constant/global
    /// statement producer (Node::ConstStatement is dead code in the parser);
    /// this API is forward plumbing for identity-based constants, mirroring
    /// register_trait/lookup_trait.
    pub fn register_constant(&self, name: String) -> ConstantId {
        let key = SymbolKey {
            parent: None,
            name: name.clone(),
            kind: SymbolKind::Constant,
        };

        // Return existing ID if already registered
        if let Some(&existing_symbol_id) = self.lookup.borrow().get(&key) {
            return ConstantId::from_symbol_id(existing_symbol_id);
        }

        let symbol_id = self.register(name, SymbolKind::Constant, None);

        ConstantId::from_symbol_id(symbol_id)
    }

    /// Look up a constant by name.
    ///
    /// Returns None if the constant is not registered.
    pub fn lookup_constant(&self, name: &str) -> Option<ConstantId> {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Constant,
        };
        self.lookup
            .borrow()
            .get(&key)
            .map(|&symbol_id| ConstantId::from_symbol_id(symbol_id))
    }

    /// Look up a symbol by (parent, name, kind).
    ///
    /// Returns None if the symbol is not registered.
    pub fn lookup(
        &self,
        name: &str,
        kind: SymbolKind,
        parent: Option<SymbolId>,
    ) -> Option<SymbolId> {
        let key = SymbolKey {
            parent,
            name: name.to_string(),
            kind,
        };
        self.lookup.borrow().get(&key).copied()
    }

    /// Get a symbol entry by its SymbolId.
    ///
    /// Returns None if the SymbolId is invalid.
    pub fn get(&self, id: SymbolId) -> Option<SymbolEntry> {
        self.symbols.borrow().get(id.0 as usize).cloned()
    }

    /// Get the kind of a symbol by its SymbolId.
    ///
    /// Returns None if the SymbolId is invalid.
    pub fn get_kind(&self, id: SymbolId) -> Option<SymbolKind> {
        self.get(id).map(|entry| entry.kind)
    }

    /// I11.0.5 Phase 4.4A.2: Get or create FunctionId by name (canonical path)
    /// Alias for register_function for clarity in canonical migration
    pub fn get_or_create_function_id(&self, name: &str) -> FunctionId {
        self.register_function(name.to_string())
    }

    /// I11.0.5 Phase 4.4A.2: Get function name by FunctionId
    pub fn get_name_for_function_id(&self, function_id: FunctionId) -> Option<String> {
        self.get_function_name(function_id)
    }

    /// I11.0.5 Phase 4.4A.2: Get or create TypeId by name (canonical path)
    pub fn get_or_create_type_id(&self, name: &str) -> TypeId {
        let key = SymbolKey {
            parent: None,
            name: name.to_string(),
            kind: SymbolKind::Type,
        };

        // Return existing ID if already registered
        if let Some(&existing_symbol_id) = self.lookup.borrow().get(&key) {
            return TypeId::from_symbol_id(existing_symbol_id);
        }

        // Register as a symbol (SymbolId is the sole owner)
        let symbol_id = self.register(name.to_string(), SymbolKind::Type, None);

        // Return TypeId as a view over SymbolId
        TypeId::from_symbol_id(symbol_id)
    }

    /// I11.0.5 Phase 4.4A.2: Get type name by TypeId
    pub fn get_name_for_type_id(&self, type_id: TypeId) -> Option<String> {
        self.get_type_name(type_id)
    }

    /// I11.0.5 Phase 4.4A.2: Get or create TraitId by name (canonical path)
    /// Alias for register_trait for clarity in canonical migration
    pub fn get_or_create_trait_id(&self, name: &str) -> TraitId {
        self.register_trait(name.to_string())
    }

    /// Get the total number of registered symbols.
    pub fn len(&self) -> usize {
        self.symbols.borrow().len()
    }

    /// Check if the symbol table is empty.
    pub fn is_empty(&self) -> bool {
        self.symbols.borrow().is_empty()
    }
}

impl Default for CanonicalSymbolTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_symbol_identity_uniqueness() {
        let mut table = CanonicalSymbolTable::new();

        // Register same symbol twice
        let id1 = table.register("List".to_string(), SymbolKind::Type, None);
        let id2 = table.register("List".to_string(), SymbolKind::Type, None);

        // Should return same SymbolId (INV-MD9)
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_symbol_identity_different_packages() {
        let mut table = CanonicalSymbolTable::new();

        // Register packages
        let pkg_a = table.register("packageA".to_string(), SymbolKind::Package, None);
        let pkg_b = table.register("packageB".to_string(), SymbolKind::Package, None);

        // Register "List" in each package
        let list_a = table.register("List".to_string(), SymbolKind::Type, Some(pkg_a));
        let list_b = table.register("List".to_string(), SymbolKind::Type, Some(pkg_b));

        // Should have different SymbolIds (different parent)
        assert_ne!(list_a, list_b);
    }

    #[test]
    fn test_deterministic_allocation() {
        let mut table1 = CanonicalSymbolTable::new();
        let mut table2 = CanonicalSymbolTable::new();

        // Register in same order to verify deterministic behavior
        let id1_a = table1.register("List".to_string(), SymbolKind::Type, None);
        let id1_b = table1.register("Map".to_string(), SymbolKind::Type, None);
        let id1_c = table1.register("Set".to_string(), SymbolKind::Type, None);

        let id2_a = table2.register("List".to_string(), SymbolKind::Type, None);
        let id2_b = table2.register("Map".to_string(), SymbolKind::Type, None);
        let id2_c = table2.register("Set".to_string(), SymbolKind::Type, None);

        // Same registration order should produce same IDs
        assert_eq!(id1_a, id2_a);
        assert_eq!(id1_b, id2_b);
        assert_eq!(id1_c, id2_c);
    }

    #[test]
    fn test_lookup_by_key() {
        let mut table = CanonicalSymbolTable::new();

        let pkg = table.register("std".to_string(), SymbolKind::Package, None);
        let list_id = table.register("List".to_string(), SymbolKind::Type, Some(pkg));

        // Lookup should find the symbol
        let found = table.lookup("List", SymbolKind::Type, Some(pkg));
        assert_eq!(found, Some(list_id));

        // Wrong kind should not find it
        let not_found = table.lookup("List", SymbolKind::Function, Some(pkg));
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_parent_child_relationship() {
        let mut table = CanonicalSymbolTable::new();

        let pkg = table.register("std".to_string(), SymbolKind::Package, None);
        let module = table.register("collections".to_string(), SymbolKind::Module, Some(pkg));
        let list = table.register("List".to_string(), SymbolKind::Type, Some(module));

        // Verify parent relationships
        let list_entry = table.get(list).unwrap();
        assert_eq!(list_entry.parent, Some(module));

        let module_entry = table.get(module).unwrap();
        assert_eq!(module_entry.parent, Some(pkg));

        let pkg_entry = table.get(pkg).unwrap();
        assert_eq!(pkg_entry.parent, None);
    }

    #[test]
    fn test_trait_registration() {
        let mut table = CanonicalSymbolTable::new();

        // Register a trait
        let trait_id1 = table.register_trait("قابل_للطباعة".to_string());
        let trait_id2 = table.register_trait("قابل_للطباعة".to_string());

        // Should return same TraitId (INV-MD9)
        assert_eq!(trait_id1, trait_id2);
    }

    #[test]
    fn test_trait_lookup() {
        let mut table = CanonicalSymbolTable::new();

        let trait_id = table.register_trait("قابل_للوصف".to_string());

        // Lookup should find the trait
        let found = table.lookup_trait("قابل_للوصف");
        assert_eq!(found, Some(trait_id));

        // Wrong name should not find it
        let not_found = table.lookup_trait("قابل_للطباعة");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_trait_identity_independent_from_symbols() {
        let mut table = CanonicalSymbolTable::new();

        // Register a trait
        let trait_id = table.register_trait("قابل_للوصف".to_string());

        // Register a type with the same name (different kind)
        let type_id = table.register("قابل_للوصف".to_string(), SymbolKind::Type, None);

        // Should have different SymbolIds (different kind)
        assert_ne!(trait_id.to_symbol_id(), type_id);
    }

    #[test]
    fn test_trait_symbol_identity_consistency() {
        let mut table = CanonicalSymbolTable::new();

        // Register a trait
        let trait_id = table.register_trait("قابل_للعرض".to_string());
        let symbol_id = trait_id.to_symbol_id();

        // TraitId should wrap the SymbolId
        assert_eq!(trait_id, TraitId::from_symbol_id(symbol_id));

        // Register the same trait again
        let trait_id2 = table.register_trait("قابل_للعرض".to_string());

        // Should return same TraitId (same SymbolId)
        assert_eq!(trait_id, trait_id2);
        assert_eq!(trait_id.to_symbol_id(), trait_id2.to_symbol_id());
    }

    #[test]
    fn test_reserved_constant_identity_support() {
        // 4.2C/C1: a constant gets a canonical ConstantId that wraps a
        // SymbolKind::Constant symbol at the top level.
        let mut table = CanonicalSymbolTable::new();
        let cid = table.register_constant("الحد_الأقصى".to_string());
        let sid = cid.to_symbol_id();
        assert_eq!(table.get(sid).unwrap().kind, SymbolKind::Constant);
        assert_eq!(table.get(sid).unwrap().parent, None);
        assert_eq!(table.lookup_constant("الحد_الأقصى"), Some(cid));
        assert_eq!(table.lookup_constant("غير_موجود"), None);
    }

    #[test]
    fn test_reserved_constant_identity_idempotent() {
        // INV-MD9: same constant name maps to the same ConstantId.
        let mut table = CanonicalSymbolTable::new();
        let c1 = table.register_constant("الحد_الأقصى".to_string());
        let c2 = table.register_constant("الحد_الأقصى".to_string());
        assert_eq!(c1, c2, "same constant name must map to same ConstantId");
        assert_ne!(c1, table.register_constant("الحد_الأدنى".to_string()));
        // Constant identity is independent from other kinds (INV-MD9)
        let type_id = table.register("الحد_الأقصى".to_string(), SymbolKind::Type, None);
        assert_ne!(c1.to_symbol_id(), type_id);
    }

    #[test]
    fn test_function_identity_idempotent() {
        // I11.0.5 Phase 4.3: same function name maps to the same FunctionId.
        let mut table = CanonicalSymbolTable::new();
        let f1 = table.register_function("اطبع".to_string());
        let f2 = table.register_function("اطبع".to_string());
        assert_eq!(f1, f2, "same function name must map to same FunctionId");
        assert_ne!(f1, table.register_function("قراءة".to_string()));
        // Function identity is independent from other kinds (INV-MD9)
        let type_id = table.register("اطبع".to_string(), SymbolKind::Type, None);
        assert_ne!(f1.to_symbol_id(), type_id);
    }

    #[test]
    fn test_function_lookup() {
        // I11.0.5 Phase 4.3: verify function lookup by name.
        let mut table = CanonicalSymbolTable::new();
        let func_id = table.register_function("دالة".to_string());

        // Lookup should find the function
        let found = table.lookup_function("دالة");
        assert_eq!(found, Some(func_id));

        // Wrong name should not find it
        let not_found = table.lookup_function("غير_موجود");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_function_identity_independent_from_symbols() {
        // I11.0.5 Phase 4.3: FunctionId is independent from other symbol kinds.
        let mut table = CanonicalSymbolTable::new();

        // Register a function
        let func_id = table.register_function("قائمة".to_string());

        // Register a type with the same name (different kind)
        let type_id = table.register("قائمة".to_string(), SymbolKind::Type, None);

        // Should have different SymbolIds (different kind)
        assert_ne!(func_id.to_symbol_id(), type_id);
    }
}
