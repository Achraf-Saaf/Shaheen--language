use std::collections::{HashMap, HashSet};
use crate::semantic::{ShahinType, TraitInfo, TraitMethodInfo};
use crate::symbol_identity::TraitId;
use crate::symbol_function_registry::FunctionId;
use crate::trait_checker::normalize_arabic_name;
use crate::trait_checker::SymbolTraitInfoRegistry;

/// Result of resolving a method on a generic TypeVar through its trait bounds.
pub struct TypeVarMethodResolution {
    pub typevar_id: usize,
    pub trait_name: String, // For diagnostics during transition
    pub trait_id: Option<TraitId>, // Canonical trait identifier (I11.0.5 Phase 4.1)
    pub method_name: String,
    pub method_id: Option<FunctionId>, // Canonical method identifier (I11.0.5 Phase 4.1)
    pub param_types: Vec<ShahinType>,
    pub return_type: ShahinType,
}

/// Resolve a trait method, searching through super traits recursively.
/// Returns the method info if found in the trait or any of its super traits.
/// I11.0.5 Phase 4.4A.1: Legacy function - only used in tests
#[cfg(test)]
fn resolve_super_trait_method<'a>(
    trait_registry: &'a HashMap<String, TraitInfo>,
    trait_name: &str,
    method_name: &str,
    visited: &mut HashSet<String>,
) -> Option<&'a TraitMethodInfo> {
    let normalized = normalize_arabic_name(trait_name);
    if !visited.insert(normalized.clone()) {
        return None;
    }
    let trait_info = trait_registry.get(&normalized)?;
    if let Some(method) = trait_info.methods.iter().find(|m| m.name == method_name) {
        return Some(method);
    }
    for bound in &trait_info.bounds {
        if let Some(method) = resolve_super_trait_method(
            trait_registry, &bound.trait_name, method_name, visited,
        ) {
            return Some(method);
        }
    }
    None
}

/// Resolve a trait method by name, searching through super traits.
/// I11.0.5 Phase 4.4A.1: Legacy function - only used in tests
#[cfg(test)]
pub fn resolve_trait_method<'a>(
    trait_registry: &'a HashMap<String, TraitInfo>,
    trait_name: &str,
    method_name: &str,
) -> Option<&'a TraitMethodInfo> {
    let mut visited = HashSet::new();
    resolve_super_trait_method(trait_registry, trait_name, method_name, &mut visited)
}

/// I11.0.5 Phase 4.4B.2.1: Canonical version using SymbolTraitInfoRegistry.
/// This is the preferred method for trait resolution.
pub fn resolve_trait_method_canonical_with_lookup<'a>(
    trait_registry: &'a SymbolTraitInfoRegistry,
    trait_name: &str,
    method_name: &str,
    symbol_table: &crate::symbol_identity::CanonicalSymbolTable,
) -> Option<&'a TraitMethodInfo> {
    // Convert trait_name to TraitId using symbol table
    let trait_id = symbol_table.lookup_trait_by_name(trait_name)?;
    let mut visited = HashSet::new();
    resolve_super_trait_method_canonical(trait_registry, trait_id, method_name, &mut visited, Some(symbol_table))
}

/// Resolve a method for a TypeVar by searching through its trait bounds.
/// Returns None if no bound trait defines the method.
/// I11.0.5 Phase 4.4A.1: Legacy function - only used in tests
#[cfg(test)]
pub fn resolve_typevar_method(
    typevar_id: usize,
    method_name: &str,
    type_bounds: &HashMap<usize, Vec<String>>,
    trait_registry: &HashMap<String, TraitInfo>,
) -> Option<TypeVarMethodResolution> {
    let bounds = type_bounds.get(&typevar_id)?;
    for bound in bounds {
        let normalized = normalize_arabic_name(bound);
        if let Some(method_info) = resolve_trait_method(trait_registry, &normalized, method_name) {
            // Get trait_id from TraitInfo if available
            let trait_id = trait_registry.get(&normalized)
                .and_then(|info| info.trait_id);
            return Some(TypeVarMethodResolution {
                typevar_id,
                trait_name: normalized.clone(),
                trait_id,
                method_name: method_name.to_string(),
                method_id: None, // Will be populated when FunctionId is available
                param_types: method_info.parameters.clone(),
                return_type: method_info.return_type.clone(),
            });
        }
    }
    None
}

/// I11.0.5 Phase 4.4B.2.1: Canonical version using SymbolTraitInfoRegistry.
/// This is the preferred method for TypeVar method resolution.
pub fn resolve_typevar_method_canonical_with_lookup(
    typevar_id: usize,
    method_name: &str,
    type_bounds: &HashMap<usize, Vec<String>>,
    trait_registry: &SymbolTraitInfoRegistry,
    symbol_table: &crate::symbol_identity::CanonicalSymbolTable,
) -> Option<TypeVarMethodResolution> {
    let bounds = type_bounds.get(&typevar_id)?;
    for bound in bounds {
        let normalized = normalize_arabic_name(bound);
        if let Some(method_info) = resolve_trait_method_canonical_with_lookup(trait_registry, &normalized, method_name, symbol_table) {
            let trait_id = symbol_table.lookup_trait_by_name(&normalized);
            return Some(TypeVarMethodResolution {
                typevar_id,
                trait_name: normalized.clone(),
                trait_id,
                method_name: method_name.to_string(),
                method_id: None, // Will be populated when FunctionId is available
                param_types: method_info.parameters.clone(),
                return_type: method_info.return_type.clone(),
            });
        }
    }
    None
}

/// Resolve an associated type name from a trait or any of its super traits.
/// I11.0.5 Phase 4.4A.1: Legacy function - only used in tests
#[cfg(test)]
fn resolve_super_trait_associated_type_name(
    trait_registry: &HashMap<String, TraitInfo>,
    trait_name: &str,
    associated_name: &str,
    visited: &mut HashSet<String>,
) -> Option<String> {
    let normalized = normalize_arabic_name(trait_name);
    if !visited.insert(normalized.clone()) {
        return None;
    }
    let trait_info = trait_registry.get(&normalized)?;
    if trait_info.associated_types.iter().any(|at| at.name == associated_name) {
        return Some(normalized);
    }
    for bound in &trait_info.bounds {
        if let Some(found) = resolve_super_trait_associated_type_name(
            trait_registry, &bound.trait_name, associated_name, visited,
        ) {
            return Some(found);
        }
    }
    None
}

/// Resolve an associated type name from a trait by searching trait bounds.
/// I11.0.5 Phase 4.4A.1: Legacy function - only used in tests
#[cfg(test)]
pub fn resolve_typevar_associated_type_name(
    typevar_id: usize,
    associated_name: &str,
    type_bounds: &HashMap<usize, Vec<String>>,
    trait_registry: &HashMap<String, TraitInfo>,
) -> Option<String> {
    let bounds = type_bounds.get(&typevar_id)?;
    for bound in bounds {
        let normalized = normalize_arabic_name(bound);
        let mut visited = HashSet::new();
        if let Some(found) = resolve_super_trait_associated_type_name(
            trait_registry, &normalized, associated_name, &mut visited,
        ) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trait_checker::detect_trait_cycle;

    fn make_trait_info(name: &str, methods: Vec<&str>, super_traits: Vec<&str>) -> TraitInfo {
        TraitInfo {
            name: name.to_string(),
            trait_id: None, // I11.0.5 Phase 4.1: will be populated later
            methods: methods.into_iter().map(|m| TraitMethodInfo {
                name: m.to_string(),
                parameters: vec![],
                return_type: ShahinType::Void,
                has_default_impl: false,
            }).collect(),
            has_default_impl: false,
            bounds: super_traits.into_iter().map(|t| crate::ast::TraitBound {
                trait_name: t.to_string(),
                generic_args: vec![],
            }).collect(),
            where_clause: None,
            is_object_safe: true,
            associated_types: vec![],
        }
    }

    #[test]
    fn test_single_super_trait_resolution() {
        let mut registry = HashMap::new();
        registry.insert("ب".to_string(), make_trait_info("ب", vec!["صوت"], vec![]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب"]));
        let result = resolve_trait_method(&registry, "أ", "صوت");
        assert!(result.is_some(), "Should find method from super trait");
        assert_eq!(result.unwrap().name, "صوت");
    }

    #[test]
    fn test_multiple_super_traits_resolution() {
        let mut registry = HashMap::new();
        registry.insert("ب".to_string(), make_trait_info("ب", vec!["صوت"], vec![]));
        registry.insert("ج".to_string(), make_trait_info("ج", vec!["حركة"], vec![]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب", "ج"]));
        assert!(resolve_trait_method(&registry, "أ", "صوت").is_some());
        assert!(resolve_trait_method(&registry, "أ", "حركة").is_some());
    }

    #[test]
    fn test_deep_chain_resolution() {
        let mut registry = HashMap::new();
        registry.insert("د".to_string(), make_trait_info("د", vec!["صوت"], vec![]));
        registry.insert("ج".to_string(), make_trait_info("ج", vec![], vec!["د"]));
        registry.insert("ب".to_string(), make_trait_info("ب", vec![], vec!["ج"]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب"]));
        let result = resolve_trait_method(&registry, "أ", "صوت");
        assert!(result.is_some(), "Should find method through deep chain");
        assert_eq!(result.unwrap().name, "صوت");
    }

    #[test]
    fn test_diamond_resolution() {
        let mut registry = HashMap::new();
        registry.insert("د".to_string(), make_trait_info("د", vec!["صوت"], vec![]));
        registry.insert("ب".to_string(), make_trait_info("ب", vec![], vec!["د"]));
        registry.insert("ج".to_string(), make_trait_info("ج", vec![], vec!["د"]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب", "ج"]));
        let result = resolve_trait_method(&registry, "أ", "صوت");
        assert!(result.is_some(), "Should resolve through diamond");
        assert_eq!(result.unwrap().name, "صوت");
    }

    #[test]
    fn test_default_method_from_super_trait() {
        let mut registry = HashMap::new();
        registry.insert("ب".to_string(), make_trait_info("ب", vec!["صوت"], vec![]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب"]));
        let result = resolve_typevar_method(0, "صوت", &HashMap::new(), &registry);
        // No type_bounds for typevar 0, so should return None
        assert!(result.is_none());
        // With bounds it should work
        let mut type_bounds = HashMap::new();
        type_bounds.insert(0, vec!["أ".to_string()]);
        let result = resolve_typevar_method(0, "صوت", &type_bounds, &registry);
        assert!(result.is_some(), "Should resolve default method from super trait via typevar bounds");
        assert_eq!(result.unwrap().method_name, "صوت");
    }

    #[test]
    fn test_cycle_detection() {
        let mut registry = HashMap::new();
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب"]));
        registry.insert("ب".to_string(), make_trait_info("ب", vec![], vec!["ج"]));
        registry.insert("ج".to_string(), make_trait_info("ج", vec![], vec!["أ"]));
        let cycle = detect_trait_cycle(&registry);
        assert!(cycle.is_some(), "Should detect cycle A→B→C→A");
        let path = cycle.unwrap();
        assert!(path.len() >= 2);
        assert_eq!(path[0], path[path.len() - 1], "Cycle should return to start");
    }

    #[test]
    fn test_no_cycle_detected_for_dag() {
        let mut registry = HashMap::new();
        registry.insert("د".to_string(), make_trait_info("د", vec![], vec![]));
        registry.insert("ج".to_string(), make_trait_info("ج", vec![], vec!["د"]));
        registry.insert("ب".to_string(), make_trait_info("ب", vec![], vec!["د"]));
        registry.insert("أ".to_string(), make_trait_info("أ", vec![], vec!["ب", "ج"]));
        assert!(detect_trait_cycle(&registry).is_none(), "DAG should have no cycles");
    }
}

/// Resolve a concrete trait implementation for a given (trait, struct, method) triple.
/// Returns the parameter and return types of the implementation.
pub fn resolve_trait_impl<'a>(
    trait_impls: &'a crate::trait_checker::TraitImplRegistry,
    trait_name: &str,
    struct_name: &str,
    method_name: &str,
) -> Option<&'a (Vec<ShahinType>, ShahinType)> {
    let normalized_trait = normalize_arabic_name(trait_name);
    let struct_impls = trait_impls.get(&normalized_trait)?;
    let (_origin, methods) = struct_impls.get(struct_name)?;
    methods.get(method_name)
}

/// I11.0.5 Phase 4.4A.3: Canonical identity-based trait impl resolution.
/// Uses TraitId, TypeId, and FunctionId instead of string names (INV-MD35).
/// Currently a placeholder - will be fully functional after write-through completion.
#[allow(dead_code)]
pub fn resolve_trait_impl_canonical<'a>(
    trait_impls: &'a crate::trait_checker::SymbolTraitImplRegistry,
    trait_id: crate::symbol_identity::TraitId,
    type_id: crate::symbol_identity::SymbolId,
    method_id: crate::symbol_identity::FunctionId,
) -> Option<&'a (Vec<ShahinType>, ShahinType)> {
    let struct_impls = trait_impls.get(&trait_id)?;
    let (_origin, methods) = struct_impls.get(&type_id)?;
    methods.get(&method_id)
}

/// I11.0.5 CRITICAL: Canonical identity-based trait method resolution.
/// Uses TraitId instead of string names (AP-02 compliance).
pub fn resolve_trait_method_canonical<'a>(
    trait_registry: &'a crate::trait_checker::SymbolTraitInfoRegistry,
    trait_id: TraitId,
    method_name: &str,
) -> Option<&'a TraitMethodInfo> {
    let mut visited = HashSet::new();
    resolve_super_trait_method_canonical(trait_registry, trait_id, method_name, &mut visited, None)
}

/// I11.0.5 Phase 4.4B.2.1: Canonical super trait method resolution using TraitId.
/// Recursively searches through super traits using TraitId instead of string names.
fn resolve_super_trait_method_canonical<'a>(
    trait_registry: &'a crate::trait_checker::SymbolTraitInfoRegistry,
    trait_id: TraitId,
    method_name: &str,
    visited: &mut HashSet<TraitId>,
    symbol_table: Option<&crate::symbol_identity::CanonicalSymbolTable>,
) -> Option<&'a TraitMethodInfo> {
    if !visited.insert(trait_id) {
        return None; // Cycle detected
    }
    
    let trait_info = trait_registry.get(&trait_id)?;
    
    // Check current trait
    if let Some(method) = trait_info.methods.iter().find(|m| m.name == method_name) {
        return Some(method);
    }
    
    // Search super traits if symbol_table is available
    if let Some(sym_table) = symbol_table {
        for bound in &trait_info.bounds {
            let bound_trait_id = sym_table.lookup_trait_by_name(&bound.trait_name);
            if let Some(bound_id) = bound_trait_id {
                if let Some(method) = resolve_super_trait_method_canonical(
                    trait_registry, bound_id, method_name, visited, symbol_table
                ) {
                    return Some(method);
                }
            }
        }
    }
    
    None
}

/// I11.0.5 CRITICAL: Canonical identity-based TypeVar method resolution.
/// Uses TraitId from canonical_type_bounds instead of String bounds (INV-MD36).
pub fn resolve_typevar_method_canonical(
    typevar_id: usize,
    method_name: &str,
    canonical_type_bounds: &HashMap<usize, Vec<TraitId>>,
    trait_registry: &crate::trait_checker::SymbolTraitInfoRegistry,
) -> Option<TypeVarMethodResolution> {
    let bounds = canonical_type_bounds.get(&typevar_id)?;
    for trait_id in bounds {
        if let Some(method_info) = resolve_trait_method_canonical(trait_registry, *trait_id, method_name) {
            return Some(TypeVarMethodResolution {
                typevar_id,
                trait_name: String::new(), // Will be populated from trait_info if needed
                trait_id: Some(*trait_id),
                method_name: method_name.to_string(),
                method_id: None, // Will be populated when FunctionId is available
                param_types: method_info.parameters.clone(),
                return_type: method_info.return_type.clone(),
            });
        }
    }
    None
}
