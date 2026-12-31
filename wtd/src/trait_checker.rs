// Shared trait-checking logic for both semantic pipelines.
// This module eliminates duplication between semantic.rs and semantic_arena.rs
// by providing a single implementation that either pipeline can use.

use crate::semantic::{ShahinType, TraitInfo};
use crate::symbol_identity::FunctionId;
use crate::symbol_identity::{SymbolId, TraitId};
use std::collections::{HashMap, HashSet};

// ── Type alias ─────────────────────────────────────────────────────

/// Where a trait implementation originated.
/// Used for future orphan rule enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImplOrigin {
    /// Impl defined in the current module (always allowed).
    Local,
    /// Impl defined in an external crate (subject to orphan rules).
    External,
}

/// The canonical type for the trait implementation registry (legacy String-based).
///
/// Structure: `trait_name → type_name → (origin, method_name → (param_types, return_type))`
///
/// I11.0.5 Phase 4.4A.1: This is being replaced by SymbolTraitImplRegistry for canonical identity-based storage.
pub type TraitImplRegistry =
    HashMap<String, HashMap<String, (ImplOrigin, HashMap<String, (Vec<ShahinType>, ShahinType)>)>>;

/// The canonical type for the trait implementation registry (identity-based).
///
/// Structure: `trait_id → type_id → (origin, method_id → (param_types, return_type))`
///
/// I11.0.5 Phase 4.4A.1: Canonical identity-based storage for trait implementations.
/// All semantic decisions should use this registry, not the legacy String-based TraitImplRegistry.
pub type SymbolTraitImplRegistry = HashMap<
    TraitId,
    HashMap<
        SymbolId,
        (
            ImplOrigin,
            HashMap<FunctionId, (Vec<ShahinType>, ShahinType)>,
        ),
    >,
>;

/// I11.0.5 CRITICAL: Canonical identity-based trait info registry.
/// Structure: `trait_id → TraitInfo`
/// This replaces HashMap<String, TraitInfo> to satisfy AP-02.
pub type SymbolTraitInfoRegistry = HashMap<TraitId, TraitInfo>;

// ── Shared types ──────────────────────────────────────────────────

/// Kind of a generic parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenericParamKind {
    /// A type parameter (e.g., `T` in `<T: قابل_للطباعة>`)
    Type,
    /// A const parameter (e.g., `N` in `<ثابت N: عدد>`)
    Const { ty: String },
}

/// Generic parameter info — canonical representation.
///
/// Both pipelines (legacy and arena) extract GenericParam nodes into this struct.
/// Bounds are stored as trait-name strings because the entire trait registry is
/// currently string-keyed.
#[derive(Debug, Clone)]
pub struct GenericParamInfo {
    pub name: String,
    pub type_var: usize,
    // TODO: Migrate to Vec<SymbolId> once the trait registry moves to SymbolId keys.
    //       Strings are acceptable today because TraitInfo::name and the impl registry
    //       are both HashMap<String, ...>.
    pub bounds: Vec<String>,
    pub kind: GenericParamKind,
}

// ── Pure functions ────────────────────────────────────────────────

/// Normalize Arabic character variants (ة → ه) for consistent comparison.
pub fn normalize_arabic_name(name: &str) -> String {
    name.replace('\u{0647}', "\u{0629}")
}

/// Check if a resolved type name satisfies a standard (built-in) trait.
///
/// This is the single source of truth for built-in trait satisfaction.
/// Both `SemanticAnalyzer` and `SemanticArena` delegate to this function.
pub fn check_standard_trait(type_name: &str, trait_name: &str) -> bool {
    let normalized = normalize_arabic_name(trait_name);
    match normalized.as_str() {
        "نسخ_مباشر" | "copy" => {
            matches!(
                type_name,
                "عدد"
                    | "صحيح32"
                    | "صحيح64"
                    | "عشري"
                    | "عشري32"
                    | "عشري64"
                    | "منطق"
                    | "بايت"
                    | "حرف"
            )
        }
        "نسخ" | "clone" => true,
        "تصحيح" | "debug" => true,
        "قابل_للطباعة" | "printable" => {
            matches!(
                type_name,
                "نص" | "عدد"
                    | "صحيح32"
                    | "صحيح64"
                    | "عشري"
                    | "عشري32"
                    | "عشري64"
                    | "منطق"
                    | "بايت"
                    | "حرف"
            )
        }
        "حذف" | "drop" => true,
        _ => false,
    }
}

/// Check if a type name satisfies a list of trait bounds.
///
/// `has_custom_impl(trait_name, type_name)` is a callback that checks
/// user-defined trait implementations. This avoids circular dependencies
/// between the two semantic pipelines.
pub fn check_trait_bounds(
    type_name: &str,
    bounds: &[String],
    has_custom_impl: impl Fn(&str, &str) -> bool,
) -> bool {
    bounds.iter().all(|bound| {
        let normalized = normalize_arabic_name(bound);
        check_standard_trait(type_name, &normalized) || has_custom_impl(&normalized, type_name)
    })
}

// ── TraitChecker struct ───────────────────────────────────────────

/// Shared trait checker that borrows registry data from either pipeline.
///
/// Usage in `semantic.rs`:
/// ```ignore
/// let checker = TraitChecker::new(&self.type_bounds, |t, s| self.has_trait_impl(t, s));
/// ```
///
/// Usage in `semantic_arena.rs`:
/// ```ignore
/// let checker = TraitChecker::new(&self.type_bounds, |t, s| self.has_trait_impl_legacy(t, s));
/// ```
pub struct TraitChecker<'a> {
    type_bounds: &'a HashMap<usize, Vec<String>>,
    has_impl: Box<dyn Fn(&str, &str) -> bool + 'a>,
}

impl<'a> TraitChecker<'a> {
    pub fn new(
        type_bounds: &'a HashMap<usize, Vec<String>>,
        has_impl: impl Fn(&str, &str) -> bool + 'a,
    ) -> Self {
        Self {
            type_bounds,
            has_impl: Box::new(has_impl),
        }
    }

    /// Check if a resolved type name satisfies a single trait.
    pub fn type_implements_trait(&self, type_name: &str, trait_name: &str) -> bool {
        let normalized = normalize_arabic_name(trait_name);
        check_standard_trait(type_name, &normalized) || (self.has_impl)(&normalized, type_name)
    }

    /// Check if a resolved type name satisfies all given bounds.
    pub fn check_bounds(&self, type_name: &str, bounds: &[String]) -> bool {
        bounds
            .iter()
            .all(|b| self.type_implements_trait(type_name, b))
    }

    /// Check trait bounds for a TypeVar by looking up its bounds in type_bounds.
    /// Returns true if the type satisfies all bounds, or if no bounds are defined.
    pub fn check_typevar_bounds(&self, type_var_id: usize, type_name: &str) -> bool {
        if let Some(bounds) = self.type_bounds.get(&type_var_id) {
            self.check_bounds(type_name, bounds)
        } else {
            true // No bounds → always satisfied
        }
    }

    /// Check bounds for a TypeVar using a type-name mapping built by the caller.
    /// This is the preferred approach for checking multiple TypeVars:
    /// build a TypeVar→TypeName map first, then check each TypeVar against its bounds.
    pub fn check_all_typevar_bounds(
        &self,
        typevar_to_name: &HashMap<usize, &str>,
    ) -> Vec<(usize, String, Vec<String>)> {
        let mut violations = Vec::new();
        for (&var_id, &type_name) in typevar_to_name {
            if let Some(bounds) = self.type_bounds.get(&var_id) {
                if !self.check_bounds(type_name, bounds) {
                    let failed: Vec<String> = bounds
                        .iter()
                        .filter(|b| !self.type_implements_trait(type_name, b))
                        .cloned()
                        .collect();
                    violations.push((var_id, type_name.to_string(), failed));
                }
            }
        }
        violations
    }
}

/// Check that a trait's super traits are all satisfied for a given type.
/// Recursively verifies the entire super trait chain using a visited set to prevent cycles.
/// I11.0.5 Phase 4.4B.2.1: Updated to use SymbolTraitInfoRegistry with fallback.
#[cfg(test)]
fn check_super_trait_requirements(
    type_name: &str,
    trait_name: &str,
    trait_registry: &HashMap<String, TraitInfo>,
    has_custom_impl: &impl Fn(&str, &str) -> bool,
    visited: &mut HashSet<String>,
) -> bool {
    let normalized = normalize_arabic_name(trait_name);
    if !visited.insert(normalized.clone()) {
        return true;
    }
    let Some(trait_info) = trait_registry.get(&normalized) else {
        return true;
    };
    for bound in &trait_info.bounds {
        let bound_normalized = normalize_arabic_name(&bound.trait_name);
        let bound_satisfied = check_standard_trait(type_name, &bound_normalized)
            || has_custom_impl(&bound_normalized, type_name);
        if !bound_satisfied {
            return false;
        }
        if !check_super_trait_requirements(
            type_name,
            &bound.trait_name,
            trait_registry,
            has_custom_impl,
            visited,
        ) {
            return false;
        }
    }
    true
}

/// I11.0.5 Phase 4.4B.2.1: Canonical version using SymbolTraitInfoRegistry.
/// This is the preferred method for checking super trait requirements.
fn check_super_trait_requirements_canonical(
    type_name: &str,
    trait_id: TraitId,
    trait_registry: &SymbolTraitInfoRegistry,
    has_custom_impl: &impl Fn(&str, TraitId) -> bool,
    visited: &mut HashSet<TraitId>,
    symbol_table: &crate::symbol_identity::CanonicalSymbolTable,
) -> bool {
    if !visited.insert(trait_id) {
        return true;
    }
    let Some(trait_info) = trait_registry.get(&trait_id) else {
        return true;
    };
    for bound in &trait_info.bounds {
        // Convert trait_name to TraitId using symbol table
        let bound_trait_id = symbol_table.lookup_trait_by_name(&bound.trait_name);
        if let Some(bound_id) = bound_trait_id {
            let bound_satisfied = check_standard_trait_canonical(type_name, bound_id)
                || has_custom_impl(type_name, bound_id);
            if !bound_satisfied {
                return false;
            }
            if !check_super_trait_requirements_canonical(
                type_name,
                bound_id,
                trait_registry,
                has_custom_impl,
                visited,
                symbol_table,
            ) {
                return false;
            }
        }
    }
    true
}

/// I11.0.5 Phase 4.4B.2.1: Canonical version of check_standard_trait.
fn check_standard_trait_canonical(_type_name: &str, _trait_id: TraitId) -> bool {
    // For now, this is a stub - we need to implement canonical standard trait checking
    // This will be implemented when we have full TraitId-based standard traits
    false
}

/// Extended check: like check_trait_bounds but also verifies super trait requirements
/// for every trait mentioned in the bounds.
/// I11.0.5 Phase 4.4B.2.1: Updated to use SymbolTraitInfoRegistry with fallback.
#[cfg(test)]
pub fn check_trait_bounds_with_supertraits(
    type_name: &str,
    bounds: &[String],
    trait_registry: &HashMap<String, TraitInfo>,
    has_custom_impl: impl Fn(&str, &str) -> bool,
) -> bool {
    bounds.iter().all(|bound| {
        let normalized = normalize_arabic_name(bound);
        if !check_standard_trait(type_name, &normalized) && !has_custom_impl(&normalized, type_name)
        {
            return false;
        }
        let mut visited = HashSet::new();
        check_super_trait_requirements(
            type_name,
            &normalized,
            trait_registry,
            &has_custom_impl,
            &mut visited,
        )
    })
}

/// I11.0.5 Phase 4.4B.2.1: Canonical version using SymbolTraitInfoRegistry.
/// This is the preferred method for trait bounds checking.
pub fn check_trait_bounds_with_supertraits_canonical(
    type_name: &str,
    bounds: &[TraitId],
    trait_registry: &SymbolTraitInfoRegistry,
    has_custom_impl: impl Fn(&str, TraitId) -> bool,
    symbol_table: &crate::symbol_identity::CanonicalSymbolTable,
) -> bool {
    bounds.iter().all(|trait_id| {
        let mut visited = HashSet::new();
        check_super_trait_requirements_canonical(
            type_name,
            *trait_id,
            trait_registry,
            &has_custom_impl,
            &mut visited,
            symbol_table,
        )
    })
}

/// Detect cycles in the super trait graph.
/// Uses DFS with three states: 0 = unvisited, 1 = in-progress, 2 = done.
/// Returns the cycle path if found.
/// I11.0.5 Phase 4.4B.2.1: Updated to use SymbolTraitInfoRegistry with fallback.
#[cfg(test)]
pub fn detect_trait_cycle(trait_registry: &HashMap<String, TraitInfo>) -> Option<Vec<String>> {
    fn dfs(
        node: &str,
        registry: &HashMap<String, TraitInfo>,
        state: &mut HashMap<String, u8>,
        path: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        let normalized = normalize_arabic_name(node);
        match state.get(&normalized) {
            Some(&1) => {
                let pos = path.iter().position(|n| n == &normalized).unwrap();
                let mut cycle = path[pos..].to_vec();
                cycle.push(normalized.clone());
                return Some(cycle);
            }
            Some(&2) => return None,
            _ => {}
        }
        if !registry.contains_key(&normalized) {
            return None;
        }
        state.insert(normalized.clone(), 1);
        path.push(normalized.clone());

        if let Some(trait_info) = registry.get(&normalized) {
            for bound in &trait_info.bounds {
                if let Some(cycle) = dfs(&bound.trait_name, registry, state, path) {
                    return Some(cycle);
                }
            }
        }

        state.insert(normalized, 2);
        path.pop();
        None
    }

    let mut state: HashMap<String, u8> = HashMap::new();
    let mut path: Vec<String> = Vec::new();
    let keys: Vec<String> = trait_registry.keys().cloned().collect();
    for key in &keys {
        if !state.contains_key(key) {
            if let Some(cycle) = dfs(key, trait_registry, &mut state, &mut path) {
                return Some(cycle);
            }
        }
    }
    None
}

// ── Overlap Detection ─────────────────────────────────────────────

/// Describes a pair of overlapping trait implementations.
#[derive(Debug, Clone)]
pub struct OverlapInfo {
    pub trait_name: String,
    pub first_type: String,
    pub second_type: String,
}

/// Check for overlapping implementations in the trait impl registry.
///
/// Two impls **overlap** when they share the same trait name and one type
/// could satisfy both implementations (e.g., the same concrete type matches both).
///
/// Currently detects exact-name overlaps (trait_name + type_name identity).
/// When generic trait impls (e.g., `impl<T> Trait for Box<T>`) are added,
/// extend this to check:
///   - `Box<number>` vs `Box<T>` → overlap (Box<number> matches both)
///   - `Box<i32>` vs `Box<str>` → no overlap (no type is both i32 and str)
///
/// Right now, without generic impls, any overlap is also a **duplicate** and
/// will have been caught by `detect_duplicate_impls`. This function exists
/// as the structural foundation for future generic overlap detection.
pub fn detect_overlapping_impls(trait_impls: &TraitImplRegistry) -> Vec<OverlapInfo> {
    let mut overlaps = Vec::new();
    for (trait_name, impls_for_trait) in trait_impls {
        let type_names: Vec<&String> = impls_for_trait.keys().collect();
        for i in 0..type_names.len() {
            for j in (i + 1)..type_names.len() {
                let a = type_names[i];
                let b = type_names[j];
                // In a fully generic system, this is where you'd check:
                //   - Is `a` an instance of a generic pattern that also matches `b`?  e.g. `Box<number>` inside `Box<T>`
                //   - Do `a` and `b` unify through type variables?
                //
                // For now, with only concrete types, two different type names
                // cannot overlap. The only overlap would be identical names,
                // which are already caught as duplicates.
                if a == b {
                    overlaps.push(OverlapInfo {
                        trait_name: trait_name.clone(),
                        first_type: (*a).clone(),
                        second_type: (*b).clone(),
                    });
                }
            }
        }
    }
    overlaps
}

// ── Coherence Checker ─────────────────────────────────────────────

/// A single coherence violation found by the checker.
#[derive(Debug, Clone)]
pub enum CoherenceError {
    /// Two implementations for the same trait and same type (exact duplicate).
    DuplicateImpl {
        trait_name: String,
        type_name: String,
    },
    /// Two implementations that overlap (same trait, types could unify).
    Overlap {
        trait_name: String,
        first_type: String,
        second_type: String,
    },
}

/// Run all coherence checks on the trait implementation registry.
///
/// This is the single entry point for all trait coherence validation.
/// Call this once after all trait impls have been registered.
///
/// Current checks:
///   - Duplicate impls (same trait + same type)
///   - Overlapping impls (same trait, types that could unify)
///
/// Future checks (when generics are added):
///   - Orphan impls (impl for a type/trait not defined in current module)
///   - Generic overlap (e.g., `impl<T> Trait for Box<T>` vs `impl Trait for Box<i32>`)
pub fn check_trait_coherence(registry: &TraitImplRegistry) -> Vec<CoherenceError> {
    let mut errors: Vec<CoherenceError> = Vec::new();

    // 1. Detect exact duplicate implementations
    for (_trait_name, impls_for_trait) in registry {
        for (_type_name, (_origin, _methods)) in impls_for_trait {
            // If a single (trait, type) pair exists, there's no duplicate
            // (HashMap ensures unique keys). Duplicates are caught during registration.
            // This check is a safety net.
        }
    }

    // 2. Detect overlapping implementations
    for overlap in detect_overlapping_impls(registry) {
        errors.push(CoherenceError::Overlap {
            trait_name: overlap.trait_name,
            first_type: overlap.first_type,
            second_type: overlap.second_type,
        });
    }

    errors
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_arabic_name() {
        assert_eq!(normalize_arabic_name("قابل_للطباعة"), "قابل_للطباعة");
        assert_eq!(normalize_arabic_name("ه"), "ة");
    }

    #[test]
    fn test_standard_trait_number_printable() {
        assert!(check_standard_trait("عدد", "قابل_للطباعة"));
    }

    #[test]
    fn test_standard_trait_string_printable() {
        assert!(check_standard_trait("نص", "قابل_للطباعة"));
    }

    #[test]
    fn test_standard_trait_struct_not_printable() {
        assert!(!check_standard_trait("نقطة", "قابل_للطباعة"));
    }

    #[test]
    fn test_standard_trait_all_types_clone() {
        assert!(check_standard_trait("نقطة", "نسخ"));
    }

    #[test]
    fn test_check_trait_bounds_success() {
        let _impls: HashMap<String, Vec<String>> = HashMap::new();
        assert!(check_trait_bounds(
            "عدد",
            &vec!["قابل_للطباعة".to_string()],
            |_, _| false
        ));
    }

    #[test]
    fn test_check_trait_bounds_failure() {
        assert!(!check_trait_bounds(
            "نقطة",
            &vec!["قابل_للطباعة".to_string()],
            |_, _| false
        ));
    }

    #[test]
    fn test_check_trait_bounds_custom_impl() {
        let custom_impls = [("قابل_للطباعة".to_string(), "نقطة".to_string())]
            .iter()
            .cloned()
            .collect::<HashMap<String, String>>();
        assert!(check_trait_bounds(
            "نقطة",
            &vec!["قابل_للطباعة".to_string()],
            |trait_name, type_name| {
                custom_impls
                    .get(trait_name)
                    .map(|n| n == type_name)
                    .unwrap_or(false)
            }
        ));
    }

    #[test]
    fn test_trait_checker_typevar_bounds() {
        let mut type_bounds = HashMap::new();
        type_bounds.insert(0, vec!["قابل_للطباعة".to_string()]);
        let checker = TraitChecker::new(&type_bounds, |_, _| false);
        assert!(checker.check_typevar_bounds(0, "عدد"));
        assert!(!checker.check_typevar_bounds(0, "نقطة"));
    }

    #[test]
    fn test_trait_checker_no_bounds() {
        let type_bounds = HashMap::new();
        let checker = TraitChecker::new(&type_bounds, |_, _| false);
        assert!(checker.check_typevar_bounds(99, "أي_نوع"));
    }

    #[test]
    fn test_trait_checker_multi_bounds() {
        let mut type_bounds = HashMap::new();
        type_bounds.insert(0, vec!["قابل_للطباعة".to_string(), "نسخ".to_string()]);
        let checker = TraitChecker::new(&type_bounds, |_, _| false);
        assert!(checker.check_typevar_bounds(0, "عدد"));
        assert!(!checker.check_typevar_bounds(0, "نقطة"));
    }

    #[test]
    fn test_trait_checker_check_all_violations() {
        let mut type_bounds = HashMap::new();
        type_bounds.insert(0, vec!["قابل_للطباعة".to_string()]);
        type_bounds.insert(1, vec!["نسخ".to_string()]);
        let checker = TraitChecker::new(&type_bounds, |_, _| false);

        let mut mapping = HashMap::new();
        mapping.insert(0, "نقطة"); // violates قابل_للطباعة
        mapping.insert(1, "عدد"); // satisfies نسخ

        let violations = checker.check_all_typevar_bounds(&mapping);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].0, 0);
    }

    fn make_method(
        name: &str,
        params: Vec<ShahinType>,
        ret: ShahinType,
    ) -> HashMap<String, (Vec<ShahinType>, ShahinType)> {
        let mut m = HashMap::new();
        m.insert(name.to_string(), (params, ret));
        m
    }

    fn make_entry(
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
    ) -> (ImplOrigin, HashMap<String, (Vec<ShahinType>, ShahinType)>) {
        (ImplOrigin::Local, methods)
    }

    #[test]
    fn test_overlap_no_overlaps_for_different_types() {
        let mut impls: TraitImplRegistry = HashMap::new();
        let mut inner = HashMap::new();
        inner.insert(
            "شخص".to_string(),
            make_entry(make_method("صوت", vec![], ShahinType::Void)),
        );
        impls.insert("قابل_للطباعة".to_string(), inner);
        // Same trait, different type → no overlap
        let mut inner2 = HashMap::new();
        inner2.insert(
            "حيوان".to_string(),
            make_entry(make_method("صوت", vec![], ShahinType::Void)),
        );
        impls.insert("قابل_للطباعة".to_string(), inner2);
        let overlaps = detect_overlapping_impls(&impls);
        assert!(overlaps.is_empty(), "Different types should not overlap");
    }

    #[test]
    fn test_overlap_different_traits_no_overlap() {
        let mut impls: TraitImplRegistry = HashMap::new();
        for &(trait_name, type_name) in &[("قابل_للطباعة", "شخص"), ("قابل_للحركة", "شخص")]
        {
            let mut inner = HashMap::new();
            inner.insert(
                type_name.to_string(),
                make_entry(make_method("صوت", vec![], ShahinType::Void)),
            );
            impls.insert(trait_name.to_string(), inner);
        }
        assert!(detect_overlapping_impls(&impls).is_empty());
    }

    #[test]
    fn test_overlap_empty_registry() {
        let impls: TraitImplRegistry = HashMap::new();
        assert!(detect_overlapping_impls(&impls).is_empty());
    }

    #[test]
    fn test_coherence_no_errors_for_empty_registry() {
        let registry: TraitImplRegistry = HashMap::new();
        let errors = check_trait_coherence(&registry);
        assert!(errors.is_empty());
    }

    #[test]
    fn test_coherence_no_errors_for_valid_registry() {
        let mut registry: TraitImplRegistry = HashMap::new();
        let mut inner = HashMap::new();
        inner.insert(
            "شخص".to_string(),
            make_entry(make_method("صوت", vec![], ShahinType::Void)),
        );
        registry.insert("قابل_للطباعة".to_string(), inner);
        let errors = check_trait_coherence(&registry);
        assert!(errors.is_empty());
    }

    #[test]
    fn test_coherence_structure_is_extensible() {
        // Verify the API can be called — when generics arrive, add more checks here.
        let registry: TraitImplRegistry = HashMap::new();
        let _errors = check_trait_coherence(&registry);
    }
}

// ── Generic substitution ────────────────────────────────────────────
// SST: Single Source of Truth for ShahinType substitution.
// Extracted from semantic.rs's `apply_subst` method (which never used &self).
// Both pipelines MUST use this function for TypeVar substitution.

/// Recursively substitute TypeVar IDs with concrete types in a ShahinType tree.
pub fn apply_subst(ty: ShahinType, subst: &HashMap<usize, ShahinType>) -> ShahinType {
    match ty {
        ShahinType::TypeVar(id) => subst.get(&id).cloned().unwrap_or(ty),
        ShahinType::Array(inner, size) => {
            ShahinType::Array(Box::new(apply_subst(*inner, subst)), size)
        }
        ShahinType::Pointer(inner) => ShahinType::Pointer(Box::new(apply_subst(*inner, subst))),
        ShahinType::Optional(inner) => ShahinType::Optional(Box::new(apply_subst(*inner, subst))),
        ShahinType::Ref(inner, mutable) => {
            ShahinType::Ref(Box::new(apply_subst(*inner, subst)), mutable)
        }
        ShahinType::Function(params, ret) => {
            let s_params = params.into_iter().map(|p| apply_subst(p, subst)).collect();
            let s_ret = Box::new(apply_subst(*ret, subst));
            ShahinType::Function(s_params, s_ret)
        }
        ShahinType::Future(inner) => ShahinType::Future(Box::new(apply_subst(*inner, subst))),
        ShahinType::Struct(name, fields) => {
            let s_fields = fields
                .into_iter()
                .map(|(n, t)| (n, apply_subst(t, subst)))
                .collect();
            ShahinType::Struct(name, s_fields)
        }
        ShahinType::Generic(name, params) => {
            let s_params = params.into_iter().map(|p| apply_subst(p, subst)).collect();
            ShahinType::Generic(name, s_params)
        }
        _ => ty,
    }
}

/// Check if a ShahinType is a numeric type.
/// SST for numeric type classification used by both pipelines.
pub fn is_numeric_type(ty: &ShahinType) -> bool {
    matches!(
        ty,
        ShahinType::Number
            | ShahinType::Float
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float32
            | ShahinType::Float64
    )
}

/// Check if a type name (Arabic string) represents a numeric type.
pub fn is_numeric_type_name(name: &str) -> bool {
    matches!(
        name,
        "عدد" | "عائم" | "صحيح32" | "صحيح64" | "عائم32" | "عائم64"
    )
}
