//! Type property information for ownership analysis.
//!
//! Determines whether a type is Copy, Move, Drop, ZeroSized, etc.
//! Uses `TypeId` (index into the arena type registry) as the key.

use std::collections::HashMap;

/// Properties of a type relevant to ownership and code generation.
#[derive(Debug, Clone)]
pub struct TypeProperties {
    /// Values of this type can be copied (e.g., integers, booleans, chars).
    pub is_copy: bool,
    /// Values of this type are moved by default (e.g., strings, structs).
    pub is_move: bool,
    /// The type has a destructor that must run when the value goes out of scope.
    pub is_drop: bool,
    /// The type occupies zero bytes at runtime.
    pub is_zero_sized: bool,
    /// The type is trivial (no destructor, simple bitwise copy is safe).
    pub is_trivial: bool,
}

impl TypeProperties {
    /// Properties for a primitive copy type (Number, Boolean, Char, Byte, etc.).
    pub fn copy_type() -> Self {
        TypeProperties {
            is_copy: true,
            is_move: true,
            is_drop: false,
            is_zero_sized: false,
            is_trivial: true,
        }
    }

    /// Properties for a move-only type (String, struct, enum, etc.).
    pub fn move_type() -> Self {
        TypeProperties {
            is_copy: false,
            is_move: true,
            is_drop: true,
            is_zero_sized: false,
            is_trivial: false,
        }
    }

    /// Properties for a zero-sized type (unit `()`, empty struct, etc.).
    pub fn zero_sized() -> Self {
        TypeProperties {
            is_copy: true,
            is_move: true,
            is_drop: false,
            is_zero_sized: true,
            is_trivial: true,
        }
    }
}

/// Registry of `TypeProperties` keyed by `TypeId`.
#[derive(Debug, Clone)]
pub struct TypePropertyMap {
    props: HashMap<usize, TypeProperties>,
}

impl TypePropertyMap {
    pub fn new() -> Self {
        TypePropertyMap {
            props: HashMap::new(),
        }
    }

    /// Register a type's properties.
    pub fn set(&mut self, type_id: usize, props: TypeProperties) {
        self.props.insert(type_id, props);
    }

    /// Get the registered properties for a TypeId.
    /// Returns `move_type()` defaults if not explicitly registered.
    pub fn get(&self, type_id: usize) -> TypeProperties {
        self.props.get(&type_id).cloned().unwrap_or_else(TypeProperties::move_type)
    }

    /// Check if a type is Copy.
    pub fn is_copy(&self, type_id: usize) -> bool {
        self.get(type_id).is_copy
    }

    /// Check if a type needs drop.
    pub fn needs_drop(&self, type_id: usize) -> bool {
        self.get(type_id).is_drop
    }

    /// Iterate over all registered (type_id, props) pairs.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &TypeProperties)> {
        self.props.iter().map(|(&k, v)| (k, v))
    }

    /// Register known primitive types.
    /// `type_ids` maps type name strings to their TypeId indices.
    pub fn register_primitives(&mut self, type_ids: &HashMap<String, usize>) {
        let copy_names: &[&str] = &[
            "Number", "Int32", "Int64", "Float", "Float32", "Float64",
            "Boolean", "Char", "Byte", "Void",
            "عدد", "عدد_صحيح", "عشري", "منطق", "حرف", "بايت", "فارغ",
            "i32", "i64", "f32", "f64", "bool", "char",
        ];
        for name in copy_names {
            if let Some(&tid) = type_ids.get(*name) {
                self.set(tid, TypeProperties::copy_type());
            }
        }
        // Void/unit is zero-sized
        for name in &["Void", "فارغ", "()"] {
            if let Some(&tid) = type_ids.get(*name) {
                self.set(tid, TypeProperties::zero_sized());
            }
        }
    }
}

impl Default for TypePropertyMap {
    fn default() -> Self {
        Self::new()
    }
}
