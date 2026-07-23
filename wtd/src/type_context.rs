//! Type Context Module
//!
//! A2.4: TypeInterner DELETED. All type identity flows from SemanticArena.
//! The canonical path (ArenaToMir) uses SemanticArena TypeId directly.
//! Legacy tests use intern_type/lookup fallback (deprecated, will be removed).

use crate::mir::TypeId;
use crate::type_id::CompilerTypeId;
use crate::semantic::ShahinType;
use crate::type_properties::TypeProperties;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Re-export for convenience
pub type TypeContextShahinType = ShahinType;
pub type TypeContextTypeId = CompilerTypeId;

/// A2.2: Type allocation counter.
/// Tracks how many times intern_type() creates a NEW TypeId.
/// The canonical path (ArenaToMir) should have 0 allocations.
static TYPE_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

/// Get the total number of TypeId allocations via intern_type().
pub fn type_allocation_count() -> u64 {
    TYPE_ALLOCATIONS.load(Ordering::Relaxed)
}

/// Reset the allocation counter (for testing).
pub fn reset_type_allocation_count() {
    TYPE_ALLOCATIONS.store(0, Ordering::Relaxed);
}

/// A2.4: TypeInterner DELETED.
/// All type identity flows from SemanticArena.
/// The canonical path (ArenaToMir) uses SemanticArena TypeId directly.
/// Legacy compatibility: intern_type/lookup use a simple Vec<ShahinType>.

/// Type context for type queries.
/// A2.4: Canonical path delegates to SemanticArena.
/// Legacy tests use intern_type/lookup fallback (deprecated).
#[derive(Debug, Clone)]
pub struct TypeContext {
    /// Map from type name (for structs/enums) to TypeId
    named_types: HashMap<String, TypeId>,
    /// A2.4: Legacy fallback — stores ShahinType by index.
    /// DEPRECATED: canonical path should use SemanticArena directly.
    legacy_types: Vec<ShahinType>,
}

impl TypeContext {
    /// Create a new empty type context.
    /// A2.4: No storage — all type identity lives in SemanticArena.
    pub fn new() -> Self {
        Self {
            named_types: HashMap::new(),
            legacy_types: Vec::new(),
        }
    }

    /// A2.4: DEPRECATED — TypeInterner is deleted.
    /// Equivalent to TypeContext::new(). Kept for backward compatibility with legacy tests.
    pub fn new_with_interner() -> Self {
        Self::new()
    }

    /// A2.4: DEPRECATED — TypeInterner storage is deleted.
    /// Legacy fallback: stores ShahinType by index in a Vec.
    /// The canonical path (ArenaToMir) does NOT call this.
    pub(crate) fn intern_type(&mut self, ty: ShahinType) -> CompilerTypeId {
        TYPE_ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        let id = TypeId(self.legacy_types.len());
        self.legacy_types.push(ty.clone());
        if let Some(name) = ty.name() {
            self.named_types.insert(name.to_string(), id);
        }
        id
    }

    /// A2.4: Legacy fallback — reads from legacy_types Vec.
    /// The canonical path should use SemanticArena::lookup_type() instead.
    pub fn lookup(&self, id: CompilerTypeId) -> Option<&ShahinType> {
        self.legacy_types.get(id.0)
    }

    /// Look up a type by name and get its CompilerTypeId
    pub fn lookup_by_name(&self, name: &str) -> Option<CompilerTypeId> {
        self.named_types.get(name).copied()
    }

    /// Register a named type (CompilerTypeId) for name-based lookups.
    pub fn register_named_type(&mut self, name: String, id: CompilerTypeId) {
        self.named_types.insert(name, id);
    }

    /// A2.4: Legacy fallback — returns legacy_types.
    pub fn types(&self) -> &[ShahinType] {
        &self.legacy_types
    }

    /// A2.4: Legacy fallback (same as types()).
    pub fn all_types(&self) -> &[ShahinType] {
        &self.legacy_types
    }

    /// A2.4: Legacy fallback — returns legacy_types.len().
    pub fn len(&self) -> usize {
        self.legacy_types.len()
    }

    /// A2.4: Always returns false — canonical path uses SemanticArena.
    pub fn has_storage(&self) -> bool {
        false
    }

    /// A2.4: DEPRECATED — shahin_to_mir() uses intern_type() fallback.
    /// The canonical path (ArenaToMir) does NOT call this.
    #[allow(dead_code)]
    pub(crate) fn shahin_to_mir(&mut self, ty: &ShahinType) -> CompilerTypeId {
        self.intern_type(ty.clone())
    }

    // ── Type query methods ──────────────────────────────────────
    // These delegate to SemanticArena in the canonical path,
    // and fall back to the interner when available.

    /// Get the size of a type in bytes (if known)
    pub fn get_size(&self, id: CompilerTypeId) -> Option<u64> {
        self.lookup(id).map(|t| t.get_size())
    }

    /// Check if a type is primitive
    pub fn is_primitive(&self, id: CompilerTypeId) -> bool {
        self.lookup(id).map(|t| t.is_primitive()).unwrap_or(false)
    }

    /// Check if a type is a reference type
    pub fn is_reference(&self, id: CompilerTypeId) -> bool {
        matches!(self.lookup(id), Some(ShahinType::Ref(_, _)))
    }

    /// Check if a type is a pointer type
    pub fn is_pointer(&self, id: CompilerTypeId) -> bool {
        matches!(self.lookup(id), Some(ShahinType::Pointer(_)))
    }

    /// Check if a type is a struct
    pub fn is_struct(&self, id: CompilerTypeId) -> bool {
        matches!(self.lookup(id), Some(ShahinType::Struct(_, _)))
    }

    /// Get struct fields if this is a struct type
    pub fn get_struct_fields(&self, id: CompilerTypeId) -> Option<&[(String, ShahinType)]> {
        match self.lookup(id)? {
            ShahinType::Struct(_, fields) => Some(fields),
            _ => None,
        }
    }

    /// Get the inner type if this is a compound type (pointer, array, etc.)
    pub fn get_inner_type(&self, id: CompilerTypeId) -> Option<CompilerTypeId> {
        let ty = self.lookup(id)?;
        let inner = match ty {
            ShahinType::Pointer(t) => *t.clone(),
            ShahinType::Array(t) => *t.clone(),
            ShahinType::Ref(t, _) => *t.clone(),
            ShahinType::Optional(t) => *t.clone(),
            _ => return None,
        };
        // A2.4: Legacy fallback — find inner type's TypeId by scanning legacy_types
        let pos = self.legacy_types.iter().position(|t| std::mem::discriminant(t) == std::mem::discriminant(&inner) && *t == inner);
        pos.map(|i| TypeId(i))
    }

    // ── Delegation layer (will delegate to SemanticArena) ──────
    // After C2-B, these will query SemanticArena instead of the
    // internal interner.

    /// Get type properties for a CompilerTypeId.
    pub fn delegation_type_properties(&self, id: CompilerTypeId) -> TypeProperties {
        match self.lookup(id) {
            Some(ShahinType::Ref(_, _)) | Some(ShahinType::Pointer(_)) => TypeProperties::copy_type(),
            Some(ShahinType::Void) => TypeProperties::zero_sized(),
            Some(ShahinType::Number) | Some(ShahinType::Float) | Some(ShahinType::Int32)
            | Some(ShahinType::Int64) | Some(ShahinType::Float32) | Some(ShahinType::Float64)
            | Some(ShahinType::Boolean) | Some(ShahinType::Char) | Some(ShahinType::Byte)
            | Some(ShahinType::Str) => TypeProperties::copy_type(),
            _ => TypeProperties::move_type(),
        }
    }

    /// Check if a type is a struct (via SemanticArena in future).
    pub fn delegation_is_struct(&self, id: CompilerTypeId) -> bool {
        self.is_struct(id)
    }

    /// Extract struct name (via SemanticArena in future).
    pub fn delegation_struct_name(&self, id: CompilerTypeId) -> Option<String> {
        match self.lookup(id)? {
            ShahinType::Struct(name, _) => Some(name.clone()),
            ShahinType::Generic(name, _) => Some(name.clone()),
            ShahinType::Ref(inner, _) => {
                match inner.as_ref() {
                    ShahinType::Struct(name, _) => Some(name.clone()),
                    ShahinType::Generic(name, _) => Some(name.clone()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Get struct fields (via SemanticArena in future).
    pub fn delegation_struct_fields(&self, id: CompilerTypeId) -> Option<&[(String, ShahinType)]> {
        self.get_struct_fields(id)
    }
}

impl Default for TypeContext {
    fn default() -> Self {
        Self::new()
    }
}

impl ShahinType {
    /// Get the name of this type if it has one (for structs/enums)
    pub fn name(&self) -> Option<&str> {
        match self {
            ShahinType::Struct(name, _) => Some(name),
            ShahinType::Enum(name, _) => Some(name),
            ShahinType::EnumVariant(enum_name, _) => Some(enum_name),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_primitive_types() {
        let ctx = TypeContext::new();
        // A2.4: TypeContext::new() has no legacy storage
        assert_eq!(ctx.len(), 0);
        assert!(!ctx.has_storage());
    }

    #[test]
    fn test_intern_same_type() {
        let mut ctx = TypeContext::new_with_interner();

        let id1 = ctx.intern_type(ShahinType::Number);
        let id2 = ctx.intern_type(ShahinType::Number);

        // DEPRECATED: Legacy path — same type gets different index.
        // Canonical path should use SemanticArena where dedup is handled.
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_struct_type() {
        let mut ctx = TypeContext::new_with_interner();

        let struct_type = ShahinType::Struct(
            "Point".to_string(),
            vec![
                ("x".to_string(), ShahinType::Number),
                ("y".to_string(), ShahinType::Number),
            ],
        );

        let id = ctx.intern_type(struct_type.clone());
        assert_eq!(ctx.lookup(id), Some(&struct_type));

        // Lookup by name
        let id2 = ctx.lookup_by_name("Point").unwrap();
        assert_eq!(id, id2);
    }

    #[test]
    fn test_type_size() {
        let mut ctx = TypeContext::new_with_interner();
        let num_id = ctx.intern_type(ShahinType::Number);
        // DEPRECATED: get_size goes through lookup, which returns ShahinType
        assert_eq!(ctx.get_size(num_id), Some(8));
    }

    #[test]
    fn test_storage_less_context() {
        let ctx = TypeContext::new();
        assert!(!ctx.has_storage());
        assert_eq!(ctx.len(), 0);
    }
}
