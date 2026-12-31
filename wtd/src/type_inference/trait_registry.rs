// ═══════════════════════════════════════════════════════════════════════
// C2.3 — Trait Registry for Type Inference.
//
// Stores trait definitions and implementation records. The trait-aware
// solver queries this registry instead of hardcoding trait satisfaction.
//
// Built-in traits are loaded from builtin_registry::std_trait_metadata()
// plus the check_standard_trait() rules — NOT hardcoded inside the solver.
//
// Design rules:
//   - TraitRegistry is populated ONCE before solving
//   - The solver only queries, never mutates the registry
//   - TypeTerm → type_name mapping is done via PrimitiveType::name()
//   - Three resolution states: Solved, NotYetKnown, Unsatisfied
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::error::{PrimitiveType, TypeTerm};
use std::collections::{HashMap, HashSet};

/// Resolution status of a trait constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraitResolution {
    /// The type is known and implements the trait.
    Solved,
    /// The type variable is not yet resolved — defer, don't fail.
    NotYetKnown,
    /// The type is known but does not implement the trait.
    Unsatisfied {
        type_name: String,
        trait_name: String,
    },
}

/// Definition of a trait (its metadata, not its implementations).
#[derive(Debug, Clone)]
pub struct TraitDefinition {
    pub name: String,
    pub methods: Vec<TraitMethodInfo>,
    pub has_default_impl: bool,
    /// Super traits (C3.4 preparation).
    pub super_traits: Vec<String>,
    /// Associated type declarations (C3.3).
    pub associated_types: Vec<AssociatedTypeEntry>,
}

/// An associated type declared in a trait.
#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedTypeEntry {
    pub name: String,
    pub bounds: Vec<String>,
    pub default_type: Option<TypeTerm>,
}

/// Information about a method declared in a trait.
#[derive(Debug, Clone, PartialEq)]
pub struct TraitMethodInfo {
    pub name: String,
    pub params: Vec<String>,
    pub return_type: String,
}

/// The trait registry — stores definitions and implementation records.
///
/// The solver queries `check_trait(type_name, trait_name)` to determine
/// if a concrete type satisfies a trait. No hardcoded matching inside
/// the solver itself.
#[derive(Clone)]
pub struct TraitRegistry {
    /// Trait definitions: trait_name → TraitDefinition
    definitions: HashMap<String, TraitDefinition>,
    /// Implementation records: trait_name → set of type names that implement it.
    impls: HashMap<String, HashSet<String>>,
    /// Method implementations: (trait_name, type_name) → method_name → signature
    impl_methods: HashMap<(String, String), HashMap<String, TraitMethodInfo>>,
    /// Associated type implementations: (trait_name, impl_type, assoc_name) → TypeTerm
    assoc_impls: HashMap<(String, String, String), TypeTerm>,
}

impl TraitRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            definitions: HashMap::new(),
            impls: HashMap::new(),
            impl_methods: HashMap::new(),
            assoc_impls: HashMap::new(),
        }
    }

    /// Create a registry pre-populated with Shahin's built-in traits.
    ///
    /// Equivalent to calling `new()` + `populate_std_traits()`.
    pub fn new_with_std_traits() -> Self {
        let mut registry = Self::new();
        registry.populate_std_traits();
        registry
    }

    /// Register a trait definition.
    pub fn register_trait(&mut self, def: TraitDefinition) {
        self.definitions.insert(def.name.clone(), def);
    }

    /// Record that a type implements a trait.
    pub fn register_impl(&mut self, trait_name: &str, type_name: &str) {
        self.impls
            .entry(trait_name.to_string())
            .or_insert_with(HashSet::new)
            .insert(type_name.to_string());
    }

    /// Register a method implementation for a specific trait + type combination.
    pub fn register_impl_method(
        &mut self,
        trait_name: &str,
        type_name: &str,
        method: TraitMethodInfo,
    ) {
        self.register_impl(trait_name, type_name);
        self.impl_methods
            .entry((trait_name.to_string(), type_name.to_string()))
            .or_insert_with(HashMap::new)
            .insert(method.name.clone(), method);
    }

    /// Register multiple implementations at once (convenience for C3.2).
    pub fn register_impls(&mut self, trait_name: &str, type_names: &[&str]) {
        for &tn in type_names {
            self.register_impl(trait_name, tn);
        }
    }

    /// Check if a type name satisfies a trait (with super trait traversal).
    ///
    /// Returns:
    /// - `Solved` if the type implements the trait (directly or via super traits)
    /// - `Unsatisfied` if the type is known but doesn't implement it
    /// - `Unsatisfied` if the trait doesn't exist at all
    pub fn check_trait(&self, type_name: &str, trait_name: &str) -> TraitResolution {
        if !self.definitions.contains_key(trait_name) {
            return TraitResolution::Unsatisfied {
                type_name: type_name.to_string(),
                trait_name: trait_name.to_string(),
            };
        }

        // Direct impl check.
        if let Some(implementors) = self.impls.get(trait_name) {
            if implementors.contains(type_name) {
                return TraitResolution::Solved;
            }
        }

        // C3.4: Super trait traversal — check if type implements any trait
        // that has `trait_name` as a super trait.
        let mut visited = HashSet::new();
        if self.check_super_traits(type_name, trait_name, &mut visited) {
            return TraitResolution::Solved;
        }

        TraitResolution::Unsatisfied {
            type_name: type_name.to_string(),
            trait_name: trait_name.to_string(),
        }
    }

    /// C3.4: Recursively check super traits with cycle detection.
    ///
    /// Returns true if `type_name` implements some trait T such that
    /// `trait_name` is a (transitive) super trait of T.
    fn check_super_traits(
        &self,
        type_name: &str,
        target_trait: &str,
        visited: &mut HashSet<String>,
    ) -> bool {
        if visited.contains(target_trait) {
            return false; // cycle
        }
        visited.insert(target_trait.to_string());

        // For each trait that type_name directly implements...
        for (impl_trait, implementors) in &self.impls {
            if implementors.contains(type_name) {
                // ...check if that trait has `target_trait` as a direct super trait.
                if let Some(def) = self.definitions.get(impl_trait) {
                    if def.super_traits.iter().any(|st| st == target_trait) {
                        return true;
                    }
                    // Recurse: check if any of impl_trait's super traits transitively have target_trait.
                    for st in &def.super_traits {
                        if self.check_super_traits_inner(type_name, target_trait, st, visited) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Inner recursive helper: checks if `current_trait` transitively contains `target_trait` as a super trait.
    fn check_super_traits_inner(
        &self,
        type_name: &str,
        target_trait: &str,
        current_trait: &str,
        visited: &mut HashSet<String>,
    ) -> bool {
        if visited.contains(current_trait) {
            return false;
        }
        visited.insert(current_trait.to_string());

        if let Some(def) = self.definitions.get(current_trait) {
            if def.super_traits.iter().any(|st| st == target_trait) {
                return true;
            }
            for st in &def.super_traits {
                if self.check_super_traits_inner(type_name, target_trait, st, visited) {
                    return true;
                }
            }
        }
        false
    }

    /// Check if a TypeTerm satisfies a trait.
    ///
    /// For inference variables (TypeTerm::Var), returns NotYetKnown.
    /// For concrete types, converts to type_name and queries the registry.
    pub fn check_type_term(&self, term: &TypeTerm, trait_name: &str) -> TraitResolution {
        match term {
            TypeTerm::Var(_) => TraitResolution::NotYetKnown,
            TypeTerm::Primitive(p) => self.check_trait(&format!("{}", p), trait_name),
            TypeTerm::Compound(c) => {
                let name = compound_type_name(c);
                self.check_trait(&name, trait_name)
            }
            TypeTerm::Marker(name) => self.check_trait(name, trait_name),
            TypeTerm::Unknown => TraitResolution::NotYetKnown,
        }
    }

    /// Check if a trait is defined in the registry.
    pub fn has_trait(&self, trait_name: &str) -> bool {
        self.definitions.contains_key(trait_name)
    }

    /// Get a trait definition by name.
    pub fn get_trait(&self, trait_name: &str) -> Option<&TraitDefinition> {
        self.definitions.get(trait_name)
    }

    /// Get all types implementing a trait.
    pub fn get_implementors(&self, trait_name: &str) -> Option<&HashSet<String>> {
        self.impls.get(trait_name)
    }

    /// C3.3.2-B: Check if a type implements a trait (direct impl only).
    ///
    /// Encapsulation API — does NOT require the trait to be defined.
    /// Use this instead of `check_trait()` when checking user-defined traits
    /// that may not have definitions registered.
    pub fn has_impl(&self, type_name: &str, trait_name: &str) -> bool {
        self.impls
            .get(trait_name)
            .map(|set| set.contains(type_name))
            .unwrap_or(false)
    }

    /// C3.3.2-B: Iterate all (trait_name, type_name) impl pairs.
    ///
    /// Encapsulation API — consumers should NOT access `impls` directly.
    /// Returns an iterator of (&trait_name, &type_name) for each registered impl.
    pub fn iter_impls(&self) -> impl Iterator<Item = (&str, &str)> {
        self.impls.iter().flat_map(|(trait_name, types)| {
            types
                .iter()
                .map(move |type_name| (trait_name.as_str(), type_name.as_str()))
        })
    }

    /// Get method info for a specific trait + type combination.
    pub fn get_impl_methods(
        &self,
        trait_name: &str,
        type_name: &str,
    ) -> Option<&HashMap<String, TraitMethodInfo>> {
        self.impl_methods
            .get(&(trait_name.to_string(), type_name.to_string()))
    }

    /// Get method info for a trait definition.
    pub fn get_trait_methods(&self, trait_name: &str) -> Vec<TraitMethodInfo> {
        self.definitions
            .get(trait_name)
            .map(|d| d.methods.clone())
            .unwrap_or_default()
    }

    /// Check if a specific method exists in a trait definition.
    pub fn has_trait_method(&self, trait_name: &str, method_name: &str) -> bool {
        self.definitions
            .get(trait_name)
            .map(|d| d.methods.iter().any(|m| m.name == method_name))
            .unwrap_or(false)
    }

    // ═══ C3.4: Method Resolution ════════════════════════════════════

    /// C3.4: Resolve a method on a type through a trait.
    ///
    /// Search order:
    ///   1. Direct impl: (trait, type) → method
    ///   2. Super traits of the trait (recursively)
    ///
    /// Returns `Some(TraitMethodInfo)` if found, `None` otherwise.
    pub fn resolve_method(
        &self,
        trait_name: &str,
        type_name: &str,
        method_name: &str,
    ) -> Option<TraitMethodInfo> {
        // 1. Direct impl method.
        if let Some(methods) = self
            .impl_methods
            .get(&(trait_name.to_string(), type_name.to_string()))
        {
            if let Some(m) = methods.get(method_name) {
                return Some(m.clone());
            }
        }

        // 2. Search super traits (with cycle detection).
        let mut visited = HashSet::new();
        self.resolve_method_super(trait_name, type_name, method_name, &mut visited)
    }

    /// C3.4: Recursively search super traits for a method.
    fn resolve_method_super(
        &self,
        trait_name: &str,
        type_name: &str,
        method_name: &str,
        visited: &mut HashSet<String>,
    ) -> Option<TraitMethodInfo> {
        if visited.contains(trait_name) {
            return None;
        }
        visited.insert(trait_name.to_string());

        let def = self.definitions.get(trait_name)?;

        for super_trait in &def.super_traits {
            // Check if (super_trait, type) has the method.
            if let Some(methods) = self
                .impl_methods
                .get(&(super_trait.clone(), type_name.to_string()))
            {
                if let Some(m) = methods.get(method_name) {
                    return Some(m.clone());
                }
            }
            // Check super trait's own super traits.
            if let Some(m) = self.resolve_method_super(super_trait, type_name, method_name, visited)
            {
                return Some(m);
            }
        }

        None
    }

    /// C3.4: Check if a method exists in a trait's definition (including super traits).
    pub fn has_method_in_hierarchy(&self, trait_name: &str, method_name: &str) -> bool {
        let mut visited = HashSet::new();
        self.has_method_in_hierarchy_inner(trait_name, method_name, &mut visited)
    }

    fn has_method_in_hierarchy_inner(
        &self,
        trait_name: &str,
        method_name: &str,
        visited: &mut HashSet<String>,
    ) -> bool {
        if visited.contains(trait_name) {
            return false;
        }
        visited.insert(trait_name.to_string());

        if let Some(def) = self.definitions.get(trait_name) {
            if def.methods.iter().any(|m| m.name == method_name) {
                return true;
            }
            for st in &def.super_traits {
                if self.has_method_in_hierarchy_inner(st, method_name, visited) {
                    return true;
                }
            }
        }
        false
    }

    /// Number of registered traits.
    pub fn trait_count(&self) -> usize {
        self.definitions.len()
    }

    /// Number of impl records.
    pub fn impl_count(&self) -> usize {
        self.impls.values().map(|s| s.len()).sum()
    }

    // ═══ C3.3: Associated Types ═══════════════════════════════════════

    /// Register an associated type implementation: (trait, impl_type, assoc_name) → concrete TypeTerm.
    pub fn register_assoc_impl(
        &mut self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
        concrete: TypeTerm,
    ) {
        self.assoc_impls.insert(
            (
                trait_name.to_string(),
                impl_type.to_string(),
                assoc_name.to_string(),
            ),
            concrete,
        );
    }

    /// Resolve an associated type for a given (trait, impl_type, assoc_name).
    /// Returns: concrete TypeTerm if found, else None.
    pub fn resolve_associated_type(
        &self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Option<TypeTerm> {
        // 1. Check explicit impl first.
        if let Some(t) = self.assoc_impls.get(&(
            trait_name.to_string(),
            impl_type.to_string(),
            assoc_name.to_string(),
        )) {
            return Some(t.clone());
        }
        // 2. Fall back to default type from declaration.
        if let Some(def) = self.definitions.get(trait_name) {
            for at in &def.associated_types {
                if at.name == assoc_name {
                    return at.default_type.clone();
                }
            }
        }
        None
    }

    /// Get all associated type declarations for a trait.
    pub fn get_assoc_decls(&self, trait_name: &str) -> Vec<&AssociatedTypeEntry> {
        self.definitions
            .get(trait_name)
            .map(|d| d.associated_types.iter().collect())
            .unwrap_or_default()
    }

    /// Number of associated type implementations.
    pub fn assoc_impl_count(&self) -> usize {
        self.assoc_impls.len()
    }

    // ═══ C3.2: Merge from Semantic Pipeline ═════════════════════════

    /// Merge user-defined trait definitions and implementations from the
    /// semantic pipeline into this registry.
    ///
    /// `trait_defs`: trait_name → (methods, has_default_impl, super_traits)
    /// `impls`: trait_name → set of type names that implement it
    /// `impl_methods`: (trait_name, type_name) → method_name → TraitMethodInfo
    pub fn merge_from_semantic(
        &mut self,
        trait_defs: &HashMap<String, (Vec<(String, Vec<String>, String)>, bool, Vec<String>)>,
        impls: &HashMap<String, HashSet<String>>,
        impl_methods: &HashMap<(String, String), HashMap<String, TraitMethodInfo>>,
    ) {
        // Merge trait definitions.
        for (name, (methods, has_default, super_traits)) in trait_defs {
            if self.definitions.contains_key(name) {
                continue; // Don't overwrite built-in traits.
            }
            self.register_trait(TraitDefinition {
                name: name.clone(),
                methods: methods
                    .iter()
                    .map(|(mname, params, ret)| TraitMethodInfo {
                        name: mname.clone(),
                        params: params.clone(),
                        return_type: ret.clone(),
                    })
                    .collect(),
                has_default_impl: *has_default,
                super_traits: super_traits.clone(),
                associated_types: vec![],
            });
        }

        // Merge implementations.
        for (trait_name, type_names) in impls {
            for type_name in type_names {
                self.register_impl(trait_name, type_name);
            }
        }

        // Merge method implementations.
        for ((trait_name, type_name), methods) in impl_methods {
            for (_method_name, info) in methods {
                self.register_impl_method(trait_name, type_name, info.clone());
                // Also ensure the impl is registered.
                self.register_impl(trait_name, type_name);
            }
        }
    }

    /// Populate built-in trait definitions and implementations.
    ///
    /// This duplicates `build_std_trait_registry()` logic but operates on an
    /// existing registry (useful for `ConstraintGen` which owns the registry).
    pub fn populate_std_traits(&mut self) {
        use crate::builtin_registry::std_trait_metadata;

        // Register trait definitions from the built-in metadata.
        for meta in std_trait_metadata() {
            let key: &str = meta.name;
            if self.definitions.contains_key(key) {
                continue;
            }
            self.register_trait(TraitDefinition {
                name: meta.name.to_string(),
                methods: meta
                    .methods
                    .iter()
                    .map(|m| TraitMethodInfo {
                        name: m.name.to_string(),
                        params: vec![],
                        return_type: m.return_type.to_string(),
                    })
                    .collect(),
                has_default_impl: meta.has_default_impl,
                super_traits: vec![],
                associated_types: vec![],
            });
        }

        let std_primitives = [
            "عدد",
            "صحيح32",
            "صحيح64",
            "عشري",
            "عشري32",
            "عشري64",
            "منطق",
            "بايت",
            "حرف",
            "نص",
        ];

        for &type_name in &std_primitives {
            self.register_impl("نسخ", type_name);
            self.register_impl("تصحيح", type_name);
            self.register_impl("حذف", type_name);
        }

        let copy_types = [
            "عدد",
            "صحيح32",
            "صحيح64",
            "عشري",
            "عشري32",
            "عشري64",
            "منطق",
            "بايت",
            "حرف",
        ];
        for &t in &copy_types {
            self.register_impl("نسخ_مباشر", t);
        }

        let printable_types = [
            "نص",
            "عدد",
            "صحيح32",
            "صحيح64",
            "عشري",
            "عشري32",
            "عشري64",
            "منطق",
            "بايت",
            "حرف",
        ];
        for &t in &printable_types {
            self.register_impl("قابل_للطباعة", t);
        }

        if !self.definitions.contains_key("قابل_للجمع") {
            self.register_trait(TraitDefinition {
                name: "قابل_للجمع".to_string(),
                methods: vec![],
                has_default_impl: false,
                super_traits: vec![],
                associated_types: vec![],
            });
        }
        let addable_types = ["عدد", "صحيح32", "صحيح64", "عشري", "عشري32", "عشري64"];
        for &t in &addable_types {
            self.register_impl("قابل_للجمع", t);
        }
    }
}

impl Default for TraitRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert a CompoundType to a readable name for registry lookup.
fn compound_type_name(c: &crate::type_inference::error::CompoundType) -> String {
    use crate::type_inference::error::CompoundType;
    match c {
        CompoundType::UnsafeFunction { .. } => "UnsafeFn".to_string(),
        CompoundType::Function { .. } => "داله".to_string(),
        CompoundType::Array { .. } => "مصفوفه".to_string(),
        CompoundType::Reference { inner, mutable } => {
            if *mutable {
                format!("&م {}", inner)
            } else {
                format!("&{}", inner)
            }
        }
        CompoundType::Optional(inner) => format!("اختياري[{}]", inner),
        CompoundType::Pointer(inner) => format!("*{}", inner),
        CompoundType::Named { name, .. } => name.clone(),
        CompoundType::TraitObject(name) => format!("dyn {}", name),
        CompoundType::Future(inner) => format!("مستقبل[{}]", inner),
        CompoundType::EnumVariant {
            enum_name,
            variant_name,
        } => {
            format!("{}::{}", enum_name, variant_name)
        }
        CompoundType::Region(inner) => format!("منطقة[{}]", inner),
        CompoundType::NamedStruct { name, .. } => name.clone(),
        CompoundType::NamedEnum { name, .. } => name.clone(),
    }
}

/// Build a TraitRegistry pre-populated with Shahin's built-in traits.
///
/// This uses `builtin_registry::std_trait_metadata()` for definitions
/// and `trait_checker::check_standard_trait()` logic for implementations.
/// The solver itself never sees this — it only sees the registry.
pub fn build_std_trait_registry() -> TraitRegistry {
    use crate::builtin_registry::std_trait_metadata;

    let mut registry = TraitRegistry::new();

    // Register trait definitions from the built-in metadata.
    for meta in std_trait_metadata() {
        registry.register_trait(TraitDefinition {
            name: meta.name.to_string(),
            methods: meta
                .methods
                .iter()
                .map(|m| TraitMethodInfo {
                    name: m.name.to_string(),
                    params: vec![],
                    return_type: m.return_type.to_string(),
                })
                .collect(),
            has_default_impl: meta.has_default_impl,
            super_traits: vec![],
            associated_types: vec![],
        });
    }

    // Register implementations based on check_standard_trait() rules.
    // This is the single source of truth for built-in trait satisfaction.
    let std_primitives = [
        ("عدد", PrimitiveType::Number),
        ("صحيح32", PrimitiveType::Int32),
        ("صحيح64", PrimitiveType::Int64),
        ("عشري", PrimitiveType::Float),
        ("عشري32", PrimitiveType::Float32),
        ("عشري64", PrimitiveType::Float64),
        ("منطق", PrimitiveType::Boolean),
        ("بايت", PrimitiveType::Byte),
        ("حرف", PrimitiveType::Char),
        ("نص", PrimitiveType::Str),
    ];

    // Track which types implement which traits via check_standard_trait.
    for &(type_name, _prim) in &std_primitives {
        // نسخ (Clone): all types
        registry.register_impl("نسخ", type_name);
        // تصحيح (Debug): all types
        registry.register_impl("تصحيح", type_name);
        // حذف (Drop): all types
        registry.register_impl("حذف", type_name);
    }

    // نسخ_مباشر (Copy): only primitives
    let copy_types = [
        "عدد",
        "صحيح32",
        "صحيح64",
        "عشري",
        "عشري32",
        "عشري64",
        "منطق",
        "بايت",
        "حرف",
    ];
    for &t in &copy_types {
        registry.register_impl("نسخ_مباشر", t);
    }

    // قابل_للطباعة (Printable): numeric, string, bool, byte, char
    let printable_types = [
        "نص",
        "عدد",
        "صحيح32",
        "صحيح64",
        "عشري",
        "عشري32",
        "عشري64",
        "منطق",
        "بايت",
        "حرف",
    ];
    for &t in &printable_types {
        registry.register_impl("قابل_للطباعة", t);
    }

    // قابل_للجمع (Addable): numeric types (not built-in trait, but used by constraint gen).
    // Register it so the solver can resolve it.
    registry.register_trait(TraitDefinition {
        name: "قابل_للجمع".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    let addable_types = ["عدد", "صحيح32", "صحيح64", "عشري", "عشري32", "عشري64"];
    for &t in &addable_types {
        registry.register_impl("قابل_للجمع", t);
    }

    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_registry() -> TraitRegistry {
        let mut r = TraitRegistry::new();
        r.register_trait(TraitDefinition {
            name: "drawable".to_string(),
            methods: vec![TraitMethodInfo {
                name: "draw".to_string(),
                params: vec![],
                return_type: "Void".to_string(),
            }],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });
        r.register_impl("drawable", "Circle");
        r.register_impl("drawable", "Square");
        r
    }

    #[test]
    fn test_trait_registered() {
        let r = make_registry();
        assert!(r.has_trait("drawable"));
        assert!(!r.has_trait("nonexistent"));
    }

    #[test]
    fn test_impl_resolved() {
        let r = make_registry();
        assert_eq!(r.check_trait("Circle", "drawable"), TraitResolution::Solved);
        assert_eq!(r.check_trait("Square", "drawable"), TraitResolution::Solved);
    }

    #[test]
    fn test_impl_not_satisfied() {
        let r = make_registry();
        assert_eq!(
            r.check_trait("Triangle", "drawable"),
            TraitResolution::Unsatisfied {
                type_name: "Triangle".to_string(),
                trait_name: "drawable".to_string(),
            }
        );
    }

    #[test]
    fn test_unknown_trait() {
        let r = make_registry();
        assert_eq!(
            r.check_trait("Circle", "unknown_trait"),
            TraitResolution::Unsatisfied {
                type_name: "Circle".to_string(),
                trait_name: "unknown_trait".to_string(),
            }
        );
    }

    #[test]
    fn test_type_term_inference_var() {
        let r = make_registry();
        let term = TypeTerm::Var(crate::type_inference::error::TypeVarKind::InferenceVar(0));
        assert_eq!(
            r.check_type_term(&term, "drawable"),
            TraitResolution::NotYetKnown
        );
    }

    #[test]
    fn test_type_term_primitive() {
        let _r = make_registry();
        // Register a trait that Number satisfies
        let mut r2 = TraitRegistry::new();
        r2.register_trait(TraitDefinition {
            name: "numeric".to_string(),
            methods: vec![],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });
        r2.register_impl("numeric", "عدد");
        let term = TypeTerm::Primitive(PrimitiveType::Number);
        assert_eq!(
            r2.check_type_term(&term, "numeric"),
            TraitResolution::Solved
        );
    }

    #[test]
    fn test_std_registry_has_traits() {
        let r = build_std_trait_registry();
        assert!(r.has_trait("نسخ"));
        assert!(r.has_trait("تصحيح"));
        assert!(r.has_trait("نسخ_مباشر"));
        assert!(r.has_trait("قابل_للطباعة"));
        assert!(r.has_trait("حذف"));
        assert!(r.has_trait("قابل_للجمع"));
    }

    #[test]
    fn test_std_registry_implementations() {
        let r = build_std_trait_registry();
        // عدد implements everything
        assert_eq!(r.check_trait("عدد", "قابل_للجمع"), TraitResolution::Solved);
        assert_eq!(
            r.check_trait("عدد", "قابل_للطباعة"),
            TraitResolution::Solved
        );
        assert_eq!(r.check_trait("عدد", "نسخ"), TraitResolution::Solved);
        assert_eq!(r.check_trait("عدد", "نسخ_مباشر"), TraitResolution::Solved);
        // نص doesn't implement قابل_للجمع
        assert_eq!(
            r.check_trait("نص", "قابل_للجمع"),
            TraitResolution::Unsatisfied {
                type_name: "نص".to_string(),
                trait_name: "قابل_للجمع".to_string(),
            }
        );
        // نص implements قابل_للطباعة
        assert_eq!(r.check_trait("نص", "قابل_للطباعة"), TraitResolution::Solved);
    }

    #[test]
    fn test_counts() {
        let r = make_registry();
        assert_eq!(r.trait_count(), 1);
        assert_eq!(r.impl_count(), 2);
    }

    // ═══ C3.2: Merge + Populate Tests ══════════════════════════════

    #[test]
    fn test_merge_from_semantic_adds_user_trait() {
        let mut r = build_std_trait_registry();
        let before_count = r.trait_count();

        let mut trait_defs = HashMap::new();
        trait_defs.insert(
            "قابل_للرسوم".to_string(),
            (
                vec![("ارسم".to_string(), vec![], "void".to_string())],
                false,
                vec![],
            ),
        );
        let mut impls = HashMap::new();
        impls.insert(
            "قابل_للرسوم".to_string(),
            ["دائرة".to_string(), "مربع".to_string()].into(),
        );
        let impl_methods = HashMap::new();

        r.merge_from_semantic(&trait_defs, &impls, &impl_methods);

        assert!(r.has_trait("قابل_للرسوم"));
        assert_eq!(r.trait_count(), before_count + 1);
        assert_eq!(
            r.check_trait("دائرة", "قابل_للرسوم"),
            TraitResolution::Solved
        );
        assert_eq!(
            r.check_trait("مربع", "قابل_للرسوم"),
            TraitResolution::Solved
        );
        assert_eq!(
            r.check_trait("مثلث", "قابل_للرسوم"),
            TraitResolution::Unsatisfied {
                type_name: "مثلث".to_string(),
                trait_name: "قابل_للرسوم".to_string(),
            }
        );
    }

    #[test]
    fn test_merge_does_not_overwrite_builtin_traits() {
        let mut r = build_std_trait_registry();
        let mut trait_defs = HashMap::new();
        // Try to register a trait named "نسخ" with an empty methods list — should be skipped.
        trait_defs.insert("نسخ".to_string(), (vec![], false, vec![]));
        let impls = HashMap::new();
        let impl_methods = HashMap::new();

        r.merge_from_semantic(&trait_defs, &impls, &impl_methods);

        // "نسخ" should still behave as the built-in Clone trait — all std types implement it.
        assert_eq!(r.check_trait("عدد", "نسخ"), TraitResolution::Solved);
    }

    #[test]
    fn test_merge_impl_methods() {
        let mut r = TraitRegistry::new();
        r.register_trait(TraitDefinition {
            name: "drawable".to_string(),
            methods: vec![TraitMethodInfo {
                name: "draw".to_string(),
                params: vec![],
                return_type: "void".to_string(),
            }],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });

        let trait_defs = HashMap::new();
        let mut impls = HashMap::new();
        impls.insert("drawable".to_string(), ["Circle".to_string()].into());

        let mut impl_methods = HashMap::new();
        let mut circle_methods = HashMap::new();
        circle_methods.insert(
            "draw".to_string(),
            TraitMethodInfo {
                name: "draw".to_string(),
                params: vec![],
                return_type: "void".to_string(),
            },
        );
        impl_methods.insert(
            ("drawable".to_string(), "Circle".to_string()),
            circle_methods,
        );

        r.merge_from_semantic(&trait_defs, &impls, &impl_methods);

        let resolved = r.resolve_method("drawable", "Circle", "draw");
        assert!(resolved.is_some());
        assert_eq!(resolved.unwrap().return_type, "void");
    }

    #[test]
    fn test_populate_std_traits_on_existing_registry() {
        let mut r = TraitRegistry::new();
        assert_eq!(r.trait_count(), 0);
        assert_eq!(r.impl_count(), 0);

        r.populate_std_traits();

        assert!(r.has_trait("نسخ"));
        assert!(r.has_trait("تصحيح"));
        assert!(r.has_trait("نسخ_مباشر"));
        assert!(r.has_trait("قابل_للطباعة"));
        assert!(r.has_trait("حذف"));
        assert!(r.has_trait("قابل_للجمع"));

        assert_eq!(r.check_trait("عدد", "قابل_للجمع"), TraitResolution::Solved);
        assert_eq!(r.check_trait("عدد", "نسخ_مباشر"), TraitResolution::Solved);
        assert_eq!(
            r.check_trait("نص", "نسخ_مباشر"),
            TraitResolution::Unsatisfied {
                type_name: "نص".to_string(),
                trait_name: "نسخ_مباشر".to_string(),
            }
        );
    }

    #[test]
    fn test_populate_std_traits_is_idempotent() {
        let mut r = build_std_trait_registry();
        let before_count = r.trait_count();
        let before_impls = r.impl_count();

        r.populate_std_traits();

        // Should not add more traits/impls since they already exist.
        assert_eq!(r.trait_count(), before_count);
        assert_eq!(r.impl_count(), before_impls);
    }

    #[test]
    fn test_registry_clone_preserves_state() {
        let mut r = build_std_trait_registry();
        r.register_trait(TraitDefinition {
            name: "user_trait".to_string(),
            methods: vec![],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });
        r.register_impl("user_trait", "MyStruct");

        let r2 = r.clone();
        assert!(r2.has_trait("user_trait"));
        assert_eq!(
            r2.check_trait("MyStruct", "user_trait"),
            TraitResolution::Solved
        );
        // Built-in traits preserved too.
        assert!(r2.has_trait("نسخ"));
    }

    // ═══ C3.3.2-B: iter_impls / impl_count API tests ════════════════

    #[test]
    fn test_iter_impls_empty() {
        let r = TraitRegistry::new();
        assert_eq!(r.iter_impls().count(), 0);
    }

    #[test]
    fn test_iter_impls_returns_all_pairs() {
        let mut r = TraitRegistry::new();
        r.register_impl("Copy", "Number");
        r.register_impl("Copy", "Bool");
        r.register_impl("Debug", "Number");

        let mut pairs: Vec<(&str, &str)> = r.iter_impls().collect();
        pairs.sort();
        assert_eq!(
            pairs,
            vec![("Copy", "Bool"), ("Copy", "Number"), ("Debug", "Number"),]
        );
    }

    #[test]
    fn test_impl_count_matches_iter() {
        let mut r = TraitRegistry::new_with_std_traits();
        r.register_impl("user_trait", "A");
        r.register_impl("user_trait", "B");

        let count = r.impl_count();
        let iter_count = r.iter_impls().count();
        assert_eq!(count, iter_count);
        assert!(count > 0);
    }

    #[test]
    fn test_iter_impls_with_std_traits() {
        let r = TraitRegistry::new_with_std_traits();
        // std traits register عدد, صحيح32, etc. for نسخ, تصحيح, حذف
        let pairs: Vec<(&str, &str)> = r.iter_impls().collect();
        assert!(!pairs.is_empty());
        // Verify some expected std pairs exist.
        assert!(pairs.iter().any(|(t, ty)| *t == "نسخ" && *ty == "عدد"));
        assert!(pairs.iter().any(|(t, ty)| *t == "تصحيح" && *ty == "نص"));
    }

    #[test]
    fn test_has_impl_returns_true_for_registered() {
        let mut r = TraitRegistry::new();
        r.register_impl("drawable", "Circle");
        assert!(r.has_impl("Circle", "drawable"));
        assert!(!r.has_impl("Square", "drawable"));
        assert!(!r.has_impl("Circle", "other_trait"));
    }

    #[test]
    fn test_has_impl_works_without_definition() {
        let mut r = TraitRegistry::new();
        // Register impl WITHOUT registering the trait definition.
        r.register_impl("user_trait", "MyType");
        // has_impl still works because it checks impls map directly.
        assert!(r.has_impl("MyType", "user_trait"));
    }

    #[test]
    fn test_has_impl_with_std_traits() {
        let r = TraitRegistry::new_with_std_traits();
        assert!(r.has_impl("عدد", "نسخ"));
        assert!(r.has_impl("نص", "تصحيح"));
        assert!(!r.has_impl("عدد", "nonexistent"));
    }
}
