//! Type Context Module
//!
//! This module provides type interning - converting semantic types (ShahinType)
//! to MIR types (TypeId). This bridges the semantic analysis phase with the
//! MIR phase of compilation.

use crate::mir::TypeId;
use crate::semantic::ShahinType;
use std::collections::HashMap;

/// Re-export for convenience
pub type TypeContextShahinType = ShahinType;
pub type TypeContextTypeId = TypeId;

/// Type context for interning types during compilation
///
/// This allows efficient type comparison using TypeId (usize) instead of
/// comparing complex ShahinType values.
#[derive(Debug, Clone)]
pub struct TypeContext {
    /// List of all interned types
    types: Vec<ShahinType>,
    /// Map from type to its ID
    type_to_id: HashMap<ShahinType, TypeId>,
    /// Map from type name (for structs/enums) to TypeId
    named_types: HashMap<String, TypeId>,
}

impl TypeContext {
    /// Create a new empty type context
    pub fn new() -> Self {
        let mut ctx = Self {
            types: Vec::new(),
            type_to_id: HashMap::new(),
            named_types: HashMap::new(),
        };

        // Pre-register primitive types
        ctx.register_primitives();

        ctx
    }

    /// Register primitive types
    fn register_primitives(&mut self) {
        // Void
        let void_id = self.intern_type(ShahinType::Void);
        debug_assert_eq!(void_id.0, 0);

        // Boolean
        let _ = self.intern_type(ShahinType::Boolean);

        // Integer types
        let _ = self.intern_type(ShahinType::Number);
        let _ = self.intern_type(ShahinType::Int32);
        let _ = self.intern_type(ShahinType::Int64);

        // Float types
        let _ = self.intern_type(ShahinType::Float);
        let _ = self.intern_type(ShahinType::Float32);
        let _ = self.intern_type(ShahinType::Float64);

        // String
        let _ = self.intern_type(ShahinType::Str);

        // Unknown
        let _ = self.intern_type(ShahinType::Unknown);
    }

    /// Intern a type, returning its TypeId
    /// If the type already exists, returns the existing ID
    pub fn intern_type(&mut self, ty: ShahinType) -> TypeId {
        // Check if type already exists
        if let Some(&id) = self.type_to_id.get(&ty) {
            return id;
        }

        // For named types (structs, enums), check named_types map
        if let Some(name) = ty.name() {
            if let Some(&id) = self.named_types.get(name) {
                return id;
            }
        }

        // Create new ID
        let id = TypeId(self.types.len());
        self.types.push(ty.clone());

        // Add to maps
        self.type_to_id.insert(ty.clone(), id);

        if let Some(name) = ty.name() {
            self.named_types.insert(name.to_string(), id);
        }

        id
    }

    /// Look up a type by its ID
    pub fn lookup(&self, id: TypeId) -> Option<&ShahinType> {
        self.types.get(id.0)
    }

    /// Look up a type by name and get its TypeId
    pub fn lookup_by_name(&self, name: &str) -> Option<TypeId> {
        self.named_types.get(name).copied()
    }

    /// Get all interned types (for debugging)
    pub fn types(&self) -> &[ShahinType] {
        &self.types
    }

    /// Get all registered types
    pub fn all_types(&self) -> &[ShahinType] {
        &self.types
    }

    /// Get the number of registered types
    pub fn len(&self) -> usize {
        self.types.len()
    }

    /// Check if the context is empty (except primitives)
    pub fn is_empty(&self) -> bool {
        self.types.len() <= 11 // 11 primitive types
    }

    /// Convert ShahinType to TypeId
    /// Convenience method that calls intern_type
    pub fn shahin_to_mir(&mut self, ty: &ShahinType) -> TypeId {
        self.intern_type(ty.clone())
    }

    /// Get the size of a type in bytes (if known)
    pub fn get_size(&self, id: TypeId) -> Option<u64> {
        self.types.get(id.0).map(|t| t.get_size())
    }

    /// Check if a type is primitive
    pub fn is_primitive(&self, id: TypeId) -> bool {
        self.types
            .get(id.0)
            .map(|t| t.is_primitive())
            .unwrap_or(false)
    }

    /// Check if a type is a reference type
    pub fn is_reference(&self, id: TypeId) -> bool {
        matches!(self.types.get(id.0), Some(ShahinType::Ref(_, _)))
    }

    /// Check if a type is a pointer type
    pub fn is_pointer(&self, id: TypeId) -> bool {
        matches!(self.types.get(id.0), Some(ShahinType::Pointer(_)))
    }

    /// Check if a type is a struct
    pub fn is_struct(&self, id: TypeId) -> bool {
        matches!(self.types.get(id.0), Some(ShahinType::Struct(_, _)))
    }

    /// Get struct fields if this is a struct type
    pub fn get_struct_fields(&self, id: TypeId) -> Option<&[(String, ShahinType)]> {
        match self.types.get(id.0)? {
            ShahinType::Struct(_, fields) => Some(fields),
            _ => None,
        }
    }

    /// Get the inner type if this is a compound type (pointer, array, etc.)
    /// Returns the TypeId of the inner type
    pub fn get_inner_type(&self, id: TypeId) -> Option<TypeId> {
        // We need to get the inner type name first, then look it up
        let inner_name = match self.types.get(id.0)? {
            ShahinType::Pointer(t) => Some(("Pointer", *t.clone())),
            ShahinType::Array(t) => Some(("Array", *t.clone())),
            ShahinType::Ref(t, _) => Some(("Ref", *t.clone())),
            ShahinType::Optional(t) => Some(("Optional", *t.clone())),
            _ => None,
        }?;

        // Manually intern the inner type without mutation
        let inner = inner_name.1;
        if let Some(&existing_id) = self.type_to_id.get(&inner) {
            return Some(existing_id);
        }

        // For compound types that we can't easily intern, return None
        // In practice, this should use a different approach
        None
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
        let mut ctx = TypeContext::new();

        // Check that primitive types are registered
        // After creating TypeContext, we should have at least the primitive types
        let void_id = ctx.intern_type(ShahinType::Void);
        assert!(ctx.len() > 0);
        assert!(void_id.0 < ctx.len());
    }

    #[test]
    fn test_intern_same_type() {
        let mut ctx = TypeContext::new();

        let id1 = ctx.intern_type(ShahinType::Number);
        let id2 = ctx.intern_type(ShahinType::Number);

        assert_eq!(id1, id2);
    }

    #[test]
    fn test_struct_type() {
        let mut ctx = TypeContext::new();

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
        let mut ctx = TypeContext::new();

        // Number should be 8 bytes (i64)
        let num_id = ctx.intern_type(ShahinType::Number);
        assert_eq!(ctx.get_size(num_id), Some(8));

        // Int32 should be 4 bytes
        let i32_id = ctx.intern_type(ShahinType::Int32);
        assert_eq!(ctx.get_size(i32_id), Some(4));
    }
}
