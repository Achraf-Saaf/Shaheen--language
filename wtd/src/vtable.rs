//! VTable Generation for Trait Objects (I10.3)
//!
//! This module implements VTable generation for trait object dynamic dispatch.
//! VTables are generated per (ConcreteType, Trait) pair and contain function pointers
//! to the monomorphized concrete implementations.
//!
//! Architecture:
//! - I10.3.1: VTable Representation (data structures)
//! - I10.3.2: VTable Builder (construction from Trait + Concrete Type)
//! - I10.3.3: Layout Validation (ensure complete VTables)
//! - I10.3.4: Caching (one VTable per ConcreteType + Trait pair)

use crate::semantic::TraitInfo;
use crate::semantic_arena::{SemanticArena, TypeId};
use std::collections::HashMap;

/// Unique identifier for a VTable
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VTableId(pub usize);

/// VTable entry for a single method
#[derive(Debug, Clone)]
pub struct VTableEntry {
    /// Method name (from trait definition)
    pub method_name: String,
    /// Function name of the concrete implementation
    pub function_name: String,
    /// Method signature (for validation)
    pub signature: String,
}

/// VTable for a trait object
#[derive(Debug, Clone)]
pub struct TraitVTable {
    /// Trait name
    pub trait_name: String,
    /// Concrete type name
    pub concrete_type: String,
    /// Size of the concrete type in bytes
    pub size: usize,
    /// Alignment requirement of the concrete type
    pub align: usize,
    /// Drop function name (for cleanup)
    pub drop_fn: Option<String>,
    /// Method entries in declaration order
    pub methods: Vec<VTableEntry>,
}

impl TraitVTable {
    /// Create a new VTable
    pub fn new(
        trait_name: String,
        concrete_type: String,
        size: usize,
        align: usize,
        drop_fn: Option<String>,
    ) -> Self {
        Self {
            trait_name,
            concrete_type,
            size,
            align,
            drop_fn,
            methods: Vec::new(),
        }
    }

    /// Add a method entry to the VTable
    ///
    /// INV-VT1: Methods must be added in declaration order
    pub fn add_method(&mut self, entry: VTableEntry) {
        self.methods.push(entry);
    }

    /// Check if the VTable is complete (all methods have implementations)
    pub fn is_complete(&self, expected_method_count: usize) -> bool {
        self.methods.len() == expected_method_count
    }

    /// Get the total size of the VTable in bytes
    ///
    /// Layout:
    /// - drop_fn: 8 bytes
    /// - size: 8 bytes
    /// - align: 8 bytes
    /// - methods: 8 bytes each
    pub fn vtable_size(&self) -> usize {
        24 + (self.methods.len() * 8)
    }
}

/// VTable Builder
///
/// Responsible for constructing VTables from trait definitions and concrete type implementations.
pub struct VTableBuilder {
    /// Cache of generated VTables: (concrete_type, trait_name) -> VTableId
    cache: HashMap<(String, String), VTableId>,
    /// Storage for VTables
    vtables: Vec<TraitVTable>,
    /// Next VTable ID
    next_id: usize,
}

impl VTableBuilder {
    /// Create a new VTable Builder
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            vtables: Vec::new(),
            next_id: 0,
        }
    }

    /// Build a VTable for a concrete type implementing a trait
    ///
    /// This is I10.3.2: VTable Builder
    ///
    /// Process:
    /// 1. Check cache for existing VTable
    /// 2. Collect trait methods in declaration order
    /// 3. For each method, find the concrete implementation
    /// 4. Build VTable with method entries
    /// 5. Validate completeness (I10.3.3)
    /// 6. Cache the result (I10.3.4)
    pub fn build_vtable(
        &mut self,
        trait_info: &TraitInfo,
        concrete_type: &str,
        concrete_size: usize,
        concrete_align: usize,
        drop_fn: Option<String>,
        method_implementations: &HashMap<String, String>, // method_name -> function_name
    ) -> Result<VTableId, String> {
        // I10.3.4: Check cache first
        let cache_key = (concrete_type.to_string(), trait_info.name.clone());
        if let Some(&cached_id) = self.cache.get(&cache_key) {
            return Ok(cached_id);
        }

        // I10.3.2: Create VTable structure
        let mut vtable = TraitVTable::new(
            trait_info.name.clone(),
            concrete_type.to_string(),
            concrete_size,
            concrete_align,
            drop_fn,
        );

        // I10.3.2: Add methods in declaration order (INV-VT1)
        for method in &trait_info.methods {
            let function_name = method_implementations
                .get(&method.name)
                .ok_or_else(|| {
                    format!(
                        "Method '{}' not implemented for type '{}' in trait '{}'",
                        method.name, concrete_type, trait_info.name
                    )
                })?;

            let entry = VTableEntry {
                method_name: method.name.clone(),
                function_name: function_name.clone(),
                signature: format!("{:?}", method.return_type),
            };

            vtable.add_method(entry);
        }

        // I10.3.3: Validate completeness
        if !vtable.is_complete(trait_info.methods.len()) {
            return Err(format!(
                "VTable incomplete for trait '{}': expected {} methods, got {}",
                trait_info.name,
                trait_info.methods.len(),
                vtable.methods.len()
            ));
        }

        // Store VTable
        let vtable_id = VTableId(self.next_id);
        self.next_id += 1;
        self.vtables.push(vtable);

        // I10.3.4: Cache the result
        self.cache.insert(cache_key, vtable_id);

        Ok(vtable_id)
    }

    /// Get a VTable by ID
    pub fn get_vtable(&self, id: VTableId) -> Option<&TraitVTable> {
        self.vtables.get(id.0)
    }

    /// Get the number of VTables
    pub fn vtable_count(&self) -> usize {
        self.vtables.len()
    }

    /// Clear the cache (for testing)
    #[cfg(test)]
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }
}

impl Default for VTableBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::{TraitInfo, TraitMethodInfo, ShahinType};

    #[test]
    fn test_vtable_creation() {
        let vtable = TraitVTable::new(
            "Display".to_string(),
            "Number".to_string(),
            8,
            8,
            Some("Number_drop".to_string()),
        );

        assert_eq!(vtable.trait_name, "Display");
        assert_eq!(vtable.concrete_type, "Number");
        assert_eq!(vtable.size, 8);
        assert_eq!(vtable.align, 8);
        assert_eq!(vtable.vtable_size(), 24); // 24 + 0 methods
    }

    #[test]
    fn test_vtable_add_method() {
        let mut vtable = TraitVTable::new(
            "Display".to_string(),
            "Number".to_string(),
            8,
            8,
            None,
        );

        vtable.add_method(VTableEntry {
            method_name: "show".to_string(),
            function_name: "Number_show".to_string(),
            signature: "String".to_string(),
        });

        assert_eq!(vtable.methods.len(), 1);
        assert_eq!(vtable.vtable_size(), 32); // 24 + 1 method
    }

    #[test]
    fn test_vtable_completeness() {
        let mut vtable = TraitVTable::new(
            "Display".to_string(),
            "Number".to_string(),
            8,
            8,
            None,
        );

        vtable.add_method(VTableEntry {
            method_name: "show".to_string(),
            function_name: "Number_show".to_string(),
            signature: "String".to_string(),
        });

        assert!(vtable.is_complete(1));
        assert!(!vtable.is_complete(2));
    }

    #[test]
    fn test_vtable_builder_cache() {
        let mut builder = VTableBuilder::new();

        let trait_info = TraitInfo {
            name: "Display".to_string(),
            trait_id: None,
            methods: vec![
                TraitMethodInfo {
                    name: "show".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
            ],
            has_default_impl: false,
            bounds: vec![],
            where_clause: None,
            is_object_safe: false,
            associated_types: vec![],
        };

        let mut implementations = HashMap::new();
        implementations.insert("show".to_string(), "Number_show".to_string());

        let id1 = builder
            .build_vtable(&trait_info, "Number", 8, 8, None, &implementations)
            .unwrap();

        let id2 = builder
            .build_vtable(&trait_info, "Number", 8, 8, None, &implementations)
            .unwrap();

        // Should return cached ID
        assert_eq!(id1, id2);
        assert_eq!(builder.vtable_count(), 1);
    }

    #[test]
    fn test_vtable_builder_different_types() {
        let mut builder = VTableBuilder::new();

        let trait_info = TraitInfo {
            name: "Display".to_string(),
            trait_id: None,
            methods: vec![
                TraitMethodInfo {
                    name: "show".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
            ],
            has_default_impl: false,
            bounds: vec![],
            where_clause: None,
            is_object_safe: false,
            associated_types: vec![],
        };

        let mut impl_number = HashMap::new();
        impl_number.insert("show".to_string(), "Number_show".to_string());

        let mut impl_string = HashMap::new();
        impl_string.insert("show".to_string(), "String_show".to_string());

        let id1 = builder
            .build_vtable(&trait_info, "Number", 8, 8, None, &impl_number)
            .unwrap();

        let id2 = builder
            .build_vtable(&trait_info, "String", 16, 8, None, &impl_string)
            .unwrap();

        // Should create different VTables
        assert_ne!(id1, id2);
        assert_eq!(builder.vtable_count(), 2);
    }

    #[test]
    fn test_vtable_builder_missing_implementation() {
        let mut builder = VTableBuilder::new();

        let trait_info = TraitInfo {
            name: "Display".to_string(),
            trait_id: None,
            methods: vec![
                TraitMethodInfo {
                    name: "show".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
            ],
            has_default_impl: false,
            bounds: vec![],
            where_clause: None,
            is_object_safe: false,
            associated_types: vec![],
        };

        let implementations = HashMap::new(); // Empty

        let result = builder.build_vtable(&trait_info, "Number", 8, 8, None, &implementations);

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not implemented"));
    }

    #[test]
    fn test_vtable_layout_deterministic() {
        let mut builder1 = VTableBuilder::new();
        let mut builder2 = VTableBuilder::new();

        let trait_info = TraitInfo {
            name: "Display".to_string(),
            trait_id: None,
            methods: vec![
                TraitMethodInfo {
                    name: "show".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
                TraitMethodInfo {
                    name: "debug".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
            ],
            has_default_impl: false,
            bounds: vec![],
            where_clause: None,
            is_object_safe: false,
            associated_types: vec![],
        };

        let mut implementations = HashMap::new();
        implementations.insert("show".to_string(), "Number_show".to_string());
        implementations.insert("debug".to_string(), "Number_debug".to_string());

        let id1 = builder1
            .build_vtable(&trait_info, "Number", 8, 8, None, &implementations)
            .unwrap();

        let id2 = builder2
            .build_vtable(&trait_info, "Number", 8, 8, None, &implementations)
            .unwrap();

        let vtable1 = builder1.get_vtable(id1).unwrap();
        let vtable2 = builder2.get_vtable(id2).unwrap();

        // INV-VT1: Same trait produces same layout
        assert_eq!(vtable1.methods.len(), vtable2.methods.len());
        assert_eq!(vtable1.methods[0].method_name, vtable2.methods[0].method_name);
        assert_eq!(vtable1.methods[1].method_name, vtable2.methods[1].method_name);
    }

    #[test]
    fn test_vtable_method_order_matches_declaration() {
        let mut builder = VTableBuilder::new();

        let trait_info = TraitInfo {
            name: "Display".to_string(),
            trait_id: None,
            methods: vec![
                TraitMethodInfo {
                    name: "first".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
                TraitMethodInfo {
                    name: "second".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
                TraitMethodInfo {
                    name: "third".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                },
            ],
            has_default_impl: false,
            bounds: vec![],
            where_clause: None,
            is_object_safe: false,
            associated_types: vec![],
        };

        let mut implementations = HashMap::new();
        implementations.insert("first".to_string(), "Number_first".to_string());
        implementations.insert("second".to_string(), "Number_second".to_string());
        implementations.insert("third".to_string(), "Number_third".to_string());

        let id = builder
            .build_vtable(&trait_info, "Number", 8, 8, None, &implementations)
            .unwrap();

        let vtable = builder.get_vtable(id).unwrap();

        // INV-VT1: Method order matches declaration order
        assert_eq!(vtable.methods[0].method_name, "first");
        assert_eq!(vtable.methods[1].method_name, "second");
        assert_eq!(vtable.methods[2].method_name, "third");
    }
}
