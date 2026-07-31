use std::collections::{HashMap, HashSet};
use crate::semantic::{ShahinType, TraitInfo, TraitMethodInfo};
use crate::ast::TraitBound;
use crate::trait_checker::normalize_arabic_name;

/// Result of resolving a method on a generic TypeVar through its trait bounds.
pub struct TypeVarMethodResolution {
    pub typevar_id: usize,
    pub trait_name: String,
    pub method_name: String,
    pub param_types: Vec<ShahinType>,
    pub return_type: ShahinType,
}

/// Depth-first search through super trait chain to find a method.
/// Uses `visited` to detect cycles.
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

/// Find a method in a trait or any of its super traits.
pub fn resolve_trait_method<'a>(
    trait_registry: &'a HashMap<String, TraitInfo>,
    trait_name: &str,
    method_name: &str,
) -> Option<&'a TraitMethodInfo> {
    let mut visited = HashSet::new();
    resolve_super_trait_method(trait_registry, trait_name, method_name, &mut visited)
}

/// Resolve a method for a TypeVar by searching through its trait bounds.
/// Returns None if no bound trait defines the method.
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
            return Some(TypeVarMethodResolution {
                typevar_id,
                trait_name: normalized,
                method_name: method_name.to_string(),
                param_types: method_info.parameters.clone(),
                return_type: method_info.return_type.clone(),
            });
        }
    }
    None
}

/// Resolve an associated type name from a trait or any of its super traits.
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
            methods: methods.into_iter().map(|m| TraitMethodInfo {
                name: m.to_string(),
                parameters: vec![],
                return_type: ShahinType::Void,
                has_default_impl: false,
            }).collect(),
            has_default_impl: false,
            bounds: super_traits.into_iter().map(|t| TraitBound {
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
