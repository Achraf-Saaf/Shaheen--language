// Associated Types Module
// Associated type declarations, implementations, and resolution

pub mod definitions;
pub mod registry;
pub mod resolver;
pub mod bounds;

pub use definitions::{
    AssociatedTypeDecl, AssociatedTypeImpl, TraitBound, Span,
};
pub use registry::AssociatedTypeRegistry;
pub use resolver::{AssociatedTypeResolver, AssociatedTypeError};
pub use bounds::{AssociatedTypeBoundsChecker, AssociatedTypeBoundError};

// Legacy associated type resolution (to be integrated)
use std::collections::HashMap;
use crate::semantic::{ShahinType, TraitInfo};

/// Result of resolving an associated type for a TypeVar through its trait bounds.
#[derive(Debug, Clone)]
pub struct AssociatedTypeResolution {
    pub typevar_id: usize,
    pub trait_name: String,
    pub associated_name: String,
    pub resolved_type: ShahinType,
}

/// Resolve an associated type for a TypeVar by searching through its trait bounds.
/// Returns the concrete type if the associated type is found in one of the bound traits.
pub fn resolve_typevar_associated_type(
    typevar_id: usize,
    associated_name: &str,
    type_bounds: &HashMap<usize, Vec<String>>,
    trait_registry: &HashMap<String, TraitInfo>,
) -> Option<AssociatedTypeResolution> {
    let bounds = type_bounds.get(&typevar_id)?;
    for bound in bounds {
        let normalized = crate::trait_checker::normalize_arabic_name(bound);
        if let Some(trait_info) = trait_registry.get(&normalized) {
            if let Some(at_info) = trait_info.associated_types.iter().find(|at| at.name == associated_name) {
                let resolved = at_info.default_type.clone()
                    .and_then(|_tid| {
                        // Map CompilerTypeId back to ShahinType
                        // For now, return a Generic type placeholder
                        Some(ShahinType::Generic(associated_name.to_string(), vec![]))
                    })
                    .unwrap_or(ShahinType::Generic(associated_name.to_string(), vec![]));
                return Some(AssociatedTypeResolution {
                    typevar_id,
                    trait_name: normalized,
                    associated_name: associated_name.to_string(),
                    resolved_type: resolved,
                });
            }
        }
    }
    None
}

/// Resolve an associated type from a concrete trait implementation.
/// For example, given `impl Iterator for MyStruct { type Item = u32; ... }`,
/// this returns `ShahinType::Number` for associated_name "Item".
pub fn resolve_impl_associated_type<'a>(
    trait_impls: &'a crate::trait_checker::TraitImplRegistry,
    trait_name: &str,
    struct_name: &str,
    associated_name: &str,
) -> Option<&'a ShahinType> {
    // TODO: When associated types are stored in trait_impls, look them up.
    // For now, return None since we haven't extended the trait_impls structure yet.
    let _ = (trait_impls, trait_name, struct_name, associated_name);
    None
}
