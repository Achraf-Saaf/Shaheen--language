// ═══════════════════════════════════════════════════════════════════════
// C2.1 — Constraint Solver with canonical TypeTerm unification.
//
// Replaces the old string-based solver. Unification operates on TypeTerm,
// substitutions map TypeVarKind → TypeTerm, and occurs check prevents
// infinite types.
//
// Design rules (from lead directive):
//   - Variable-to-variable unification (α = β)
//   - Variable-to-concrete unification (α = عدد)
//   - Compound type unification (α = Function(β, γ))
//   - Occurs check (α = List<α> → error)
//   - Path compression on substitution lookup
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::error::{
    ConstraintOrigin, TypeConstraint, TypeError, TypeTerm, TypeVarKind,
};
use crate::type_inference::trait_registry::{TraitRegistry, TraitResolution};
use crate::type_inference::error::CompoundType;
use std::collections::HashMap;

/// Solution from constraint solving.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    /// Substitution mapping from inference variable IDs to their resolved types.
    pub substitutions: HashMap<usize, TypeTerm>,
    /// Whether solving was successful.
    pub success: bool,
}

/// Constraint solver with canonical TypeTerm unification.
pub struct ConstraintSolver {
    constraints: Vec<TypeConstraint>,
    /// Substitution: inference_var_id → resolved TypeTerm.
    substitutions: HashMap<usize, TypeTerm>,
    /// Variable currently being unified (cycle detection stack).
    in_progress: Vec<usize>,
    /// C3.3.4: Optional trait registry for trait constraint verification.
    /// When set, the solver can handle trait constraints directly.
    trait_registry: Option<*const TraitRegistry>,
}

impl ConstraintSolver {
    /// Create a new constraint solver.
    pub fn new(constraints: Vec<TypeConstraint>) -> Self {
        Self {
            constraints,
            substitutions: HashMap::new(),
            in_progress: Vec::new(),
            trait_registry: None,
        }
    }

    /// C3.3.4: Set the trait registry for trait constraint verification.
    pub fn set_trait_registry(&mut self, registry: &TraitRegistry) {
        self.trait_registry = Some(registry as *const _);
    }

    /// C3.3.4: Add a trait constraint to the solver.
    pub fn add_trait_constraint(&mut self, type_var: TypeVarKind, trait_name: String) {
        self.constraints.push(TypeConstraint::Trait {
            type_var,
            trait_name,
            origin: ConstraintOrigin::TraitBound,
        });
    }

    /// C3.3.4: Get the trait registry if set.
    fn get_trait_registry(&self) -> Option<&TraitRegistry> {
        self.trait_registry.map(|r| unsafe { &*r })
    }

    /// Solve all constraints via unification.
    pub fn solve(&mut self) -> Result<Solution, TypeError> {
        let constraints = self.constraints.clone();
        let mut trait_constraints = Vec::new();
        
        for constraint in &constraints {
            match constraint {
                TypeConstraint::Equality { lhs, rhs, origin } => {
                    self.unify_var_term(lhs, rhs, origin)?;
                }
                TypeConstraint::Trait { type_var, trait_name, .. } => {
                    // C3.3.4: Collect trait constraints for verification
                    trait_constraints.push((type_var.clone(), trait_name.clone()));
                }
            }
        }

        // Resolve all substitution chains before returning the solution.
        let resolved: HashMap<usize, TypeTerm> = self
            .substitutions
            .iter()
            .map(|(&id, term)| (id, self.resolve_term(term)))
            .collect();

        // C3.3.4: Verify trait constraints if registry is set
        if let Some(registry) = self.get_trait_registry() {
            self.verify_traits(&resolved, &trait_constraints, registry)?;
        }

        Ok(Solution {
            substitutions: resolved,
            success: true,
        })
    }

    /// C3.3.4: Verify that all trait constraints are satisfied.
    fn verify_traits(
        &self,
        substitutions: &HashMap<usize, TypeTerm>,
        trait_constraints: &[(TypeVarKind, String)],
        registry: &TraitRegistry,
    ) -> Result<(), TypeError> {
        for (var, trait_name) in trait_constraints {
            // Resolve the variable to its concrete type.
            let resolved = match var {
                TypeVarKind::InferenceVar(id) => {
                    if let Some(term) = substitutions.get(id) {
                        term.clone()
                    } else {
                        return Err(TypeError::UnsolvedTypeVar(*id));
                    }
                }
                TypeVarKind::GenericParam(id) => {
                    if let Some(term) = substitutions.get(id) {
                        term.clone()
                    } else {
                        return Err(TypeError::UnsolvedTypeVar(*id));
                    }
                }
                TypeVarKind::LifetimeVar(_) => {
                    // Lifetime vars don't participate in trait checking.
                    continue;
                }
            };

            // Skip inference variables that remain unresolved after solving.
            if resolved.is_inference_var() {
                continue;
            }

            // Query the registry.
            let resolution = registry.check_type_term(&resolved, trait_name);
            match resolution {
                TraitResolution::Solved => {}
                TraitResolution::NotYetKnown => {
                    // Deferred — don't fail, don't succeed.
                    continue;
                }
                TraitResolution::Unsatisfied { type_name, trait_name } => {
                    return Err(TypeError::TraitNotImplemented {
                        type_name,
                        trait_name,
                    });
                }
            }
        }

        Ok(())
    }

    /// Unify a TypeVarKind with a TypeTerm.
    ///
    /// This is the core unification step. It handles:
    /// 1. Variable → concrete type
    /// 2. Variable → variable (link two variables)
    /// 3. Variable → compound type (with occurs check)
    fn unify_var_term(
        &mut self,
        var: &TypeVarKind,
        term: &TypeTerm,
        origin: &ConstraintOrigin,
    ) -> Result<(), TypeError> {
        match var {
            TypeVarKind::InferenceVar(id) => {
                self.unify_inference_var(*id, term, origin)
            }
            TypeVarKind::GenericParam(id) => {
                // Generic params unify like inference vars but without cycle tracking.
                if let Some(existing) = self.substitutions.get(id) {
                    let resolved_existing = existing.clone();
                    let resolved_term = self.resolve_term(term);
                    if resolved_existing != resolved_term {
                        return Err(TypeError::Mismatch {
                            expected: resolved_existing,
                            found: resolved_term,
                            origin: origin.clone(),
                        });
                    }
                } else {
                    self.substitutions.insert(*id, term.clone());
                }
                Ok(())
            }
            TypeVarKind::LifetimeVar(id) => {
                // Lifetime vars: same logic as generic params for now.
                if let Some(existing) = self.substitutions.get(id) {
                    let resolved_existing = existing.clone();
                    let resolved_term = self.resolve_term(term);
                    if resolved_existing != resolved_term {
                        return Err(TypeError::Mismatch {
                            expected: resolved_existing,
                            found: resolved_term,
                            origin: origin.clone(),
                        });
                    }
                } else {
                    self.substitutions.insert(*id, term.clone());
                }
                Ok(())
            }
        }
    }

    /// Unify an inference variable with a type term.
    fn unify_inference_var(
        &mut self,
        id: usize,
        term: &TypeTerm,
        origin: &ConstraintOrigin,
    ) -> Result<(), TypeError> {
        // Follow substitution chain: resolve the term first.
        let resolved_term = self.resolve_term(term);

        // If the resolved term IS the same variable, we're done (reflexive).
        if let TypeTerm::Var(TypeVarKind::InferenceVar(other_id)) = &resolved_term {
            if *other_id == id {
                return Ok(());
            }
            // Variable-to-variable: check for cycles.
            if self.in_progress.contains(other_id) {
                return Err(TypeError::CyclicTypeVar(self.in_progress.clone()));
            }
        }

        // Occurs check: ensure `id` does not appear inside `resolved_term`.
        if resolved_term.occurs(id) {
            return Err(TypeError::OccursCheck {
                var_id: id,
                occurs_in: resolved_term,
            });
        }

        // If we already have a substitution for this variable, check consistency.
        if let Some(existing) = self.substitutions.get(&id) {
            let resolved_existing = self.resolve_term(existing);
            if resolved_existing != resolved_term {
                return Err(TypeError::Mismatch {
                    expected: resolved_existing,
                    found: resolved_term,
                    origin: origin.clone(),
                });
            }
            return Ok(());
        }

        // Add new substitution.
        self.substitutions.insert(id, resolved_term);
        Ok(())
    }

    /// Fully resolve a TypeTerm by following all substitution chains.
    ///
    /// Path compression: if α → β → عدد, resolve(α) returns عدد.
    fn resolve_term(&self, term: &TypeTerm) -> TypeTerm {
        match term {
            TypeTerm::Var(TypeVarKind::InferenceVar(id)) => {
                if let Some(subst) = self.substitutions.get(id) {
                    self.resolve_term(subst)
                } else {
                    term.clone()
                }
            }
            TypeTerm::Var(TypeVarKind::GenericParam(id)) => {
                if let Some(subst) = self.substitutions.get(id) {
                    self.resolve_term(subst)
                } else {
                    term.clone()
                }
            }
            TypeTerm::Compound(CompoundType::Function { params, ret }) => {
                TypeTerm::Compound(CompoundType::Function {
                    params: params.iter().map(|p| self.resolve_term(p)).collect(),
                    ret: Box::new(self.resolve_term(ret)),
                })
            }
            TypeTerm::Compound(CompoundType::Array { element, len }) => {
                TypeTerm::Compound(CompoundType::Array {
                    element: Box::new(self.resolve_term(element)),
                    len: *len,
                })
            }
            TypeTerm::Compound(CompoundType::Reference { inner, mutable }) => {
                TypeTerm::Compound(CompoundType::Reference {
                    inner: Box::new(self.resolve_term(inner)),
                    mutable: *mutable,
                })
            }
            TypeTerm::Compound(CompoundType::Optional(inner)) => {
                TypeTerm::Compound(CompoundType::Optional(Box::new(self.resolve_term(inner))))
            }
            TypeTerm::Compound(CompoundType::Pointer(inner)) => {
                TypeTerm::Compound(CompoundType::Pointer(Box::new(self.resolve_term(inner))))
            }
            TypeTerm::Compound(CompoundType::Named { name, args }) => {
                TypeTerm::Compound(CompoundType::Named {
                    name: name.clone(),
                    args: args.iter().map(|a| self.resolve_term(a)).collect(),
                })
            }
            TypeTerm::Compound(CompoundType::Future(inner)) => {
                TypeTerm::Compound(CompoundType::Future(Box::new(self.resolve_term(inner))))
            }
            TypeTerm::Compound(CompoundType::Region(inner)) => {
                TypeTerm::Compound(CompoundType::Region(Box::new(self.resolve_term(inner))))
            }
            TypeTerm::Compound(CompoundType::NamedStruct { name, fields }) => {
                TypeTerm::Compound(CompoundType::NamedStruct {
                    name: name.clone(),
                    fields: fields.iter().map(|(n, t)| (n.clone(), self.resolve_term(t))).collect(),
                })
            }
            TypeTerm::Compound(CompoundType::NamedEnum { name, variants }) => {
                TypeTerm::Compound(CompoundType::NamedEnum {
                    name: name.clone(),
                    variants: variants.iter().map(|(n, ts)| {
                        (n.clone(), ts.iter().map(|t| self.resolve_term(t)).collect())
                    }).collect(),
                })
            }
            other => other.clone(),
        }
    }

    /// Unify two terms directly (for cases where both sides might be vars).
    pub fn unify_terms(
        &mut self,
        a: &TypeTerm,
        b: &TypeTerm,
        origin: &ConstraintOrigin,
    ) -> Result<(), TypeError> {
        let ra = self.resolve_term(a);
        let rb = self.resolve_term(b);

        match (&ra, &rb) {
            // Both are the same after resolution → OK
            _ if ra == rb => Ok(()),

            // Left is an inference var → unify var with right
            (TypeTerm::Var(TypeVarKind::InferenceVar(id)), _) => {
                self.unify_inference_var(*id, &rb, origin)
            }

            // Right is an inference var → unify var with left
            (_, TypeTerm::Var(TypeVarKind::InferenceVar(id))) => {
                self.unify_inference_var(*id, &ra, origin)
            }

            // Both are compound with same shape → unify recursively
            (
                TypeTerm::Compound(CompoundType::Function { params: p1, ret: r1 }),
                TypeTerm::Compound(CompoundType::Function { params: p2, ret: r2 }),
            ) => {
                if p1.len() != p2.len() {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                for (a, b) in p1.iter().zip(p2.iter()) {
                    self.unify_terms(a, b, origin)?;
                }
                self.unify_terms(r1, r2, origin)
            }

            (
                TypeTerm::Compound(CompoundType::Array {
                    element: e1, len: l1,
                }),
                TypeTerm::Compound(CompoundType::Array {
                    element: e2, len: l2,
                }),
            ) => {
                if l1 != l2 {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                self.unify_terms(e1, e2, origin)
            }

            (
                TypeTerm::Compound(CompoundType::Reference {
                    inner: i1, mutable: m1,
                }),
                TypeTerm::Compound(CompoundType::Reference {
                    inner: i2, mutable: m2,
                }),
            ) => {
                if m1 != m2 {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                self.unify_terms(i1, i2, origin)
            }

            (
                TypeTerm::Compound(CompoundType::Named { name: n1, args: a1 }),
                TypeTerm::Compound(CompoundType::Named { name: n2, args: a2 }),
            ) => {
                if n1 != n2 || a1.len() != a2.len() {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                for (a, b) in a1.iter().zip(a2.iter()) {
                    self.unify_terms(a, b, origin)?;
                }
                Ok(())
            }

            // C3.1: Future unification
            (
                TypeTerm::Compound(CompoundType::Future(inner1)),
                TypeTerm::Compound(CompoundType::Future(inner2)),
            ) => self.unify_terms(inner1, inner2, origin),

            // C3.1: Region unification
            (
                TypeTerm::Compound(CompoundType::Region(inner1)),
                TypeTerm::Compound(CompoundType::Region(inner2)),
            ) => self.unify_terms(inner1, inner2, origin),

            // C3.1: EnumVariant unification
            (
                TypeTerm::Compound(CompoundType::EnumVariant { enum_name: e1, variant_name: v1 }),
                TypeTerm::Compound(CompoundType::EnumVariant { enum_name: e2, variant_name: v2 }),
            ) => {
                if e1 == e2 && v1 == v2 {
                    Ok(())
                } else {
                    Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    })
                }
            }

            // C3.1: NamedStruct unification
            (
                TypeTerm::Compound(CompoundType::NamedStruct { name: n1, fields: f1 }),
                TypeTerm::Compound(CompoundType::NamedStruct { name: n2, fields: f2 }),
            ) => {
                if n1 != n2 || f1.len() != f2.len() {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                for ((fn1, ft1), (fn2, ft2)) in f1.iter().zip(f2.iter()) {
                    if fn1 != fn2 {
                        return Err(TypeError::Mismatch {
                            expected: ra,
                            found: rb,
                            origin: origin.clone(),
                        });
                    }
                    self.unify_terms(ft1, ft2, origin)?;
                }
                Ok(())
            }

            // C3.1: NamedEnum unification
            (
                TypeTerm::Compound(CompoundType::NamedEnum { name: n1, variants: v1 }),
                TypeTerm::Compound(CompoundType::NamedEnum { name: n2, variants: v2 }),
            ) => {
                if n1 != n2 || v1.len() != v2.len() {
                    return Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    });
                }
                for ((vn1, vt1), (vn2, vt2)) in v1.iter().zip(v2.iter()) {
                    if vn1 != vn2 || vt1.len() != vt2.len() {
                        return Err(TypeError::Mismatch {
                            expected: ra,
                            found: rb,
                            origin: origin.clone(),
                        });
                    }
                    for (t1, t2) in vt1.iter().zip(vt2.iter()) {
                        self.unify_terms(t1, t2, origin)?;
                    }
                }
                Ok(())
            }

            // C3.1: Marker unification
            (TypeTerm::Marker(m1), TypeTerm::Marker(m2)) => {
                if m1 == m2 {
                    Ok(())
                } else {
                    Err(TypeError::Mismatch {
                        expected: ra,
                        found: rb,
                        origin: origin.clone(),
                    })
                }
            }

            // Mismatch
            _ => Err(TypeError::Mismatch {
                expected: ra,
                found: rb,
                origin: origin.clone(),
            }),
        }
    }

    /// Get the current substitutions.
    pub fn get_substitutions(&self) -> &HashMap<usize, TypeTerm> {
        &self.substitutions
    }

    /// Reset the solver.
    pub fn reset(&mut self) {
        self.substitutions.clear();
        self.in_progress.clear();
    }
}

impl Default for ConstraintSolver {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_inference::error::PrimitiveType;

    fn num() -> TypeTerm {
        TypeTerm::Primitive(PrimitiveType::Number)
    }

    fn string() -> TypeTerm {
        TypeTerm::Primitive(PrimitiveType::Str)
    }

    fn var(id: usize) -> TypeVarKind {
        TypeVarKind::InferenceVar(id)
    }

    #[test]
    fn test_unify_simple() {
        let constraints = vec![TypeConstraint::Equality {
            lhs: var(0),
            rhs: num(),
            origin: ConstraintOrigin::Assignment,
        }];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve().unwrap();

        assert_eq!(result.substitutions.get(&0), Some(&num()));
        assert!(result.success);
    }

    #[test]
    fn test_unify_multiple() {
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: var(0),
                rhs: num(),
                origin: ConstraintOrigin::Assignment,
            },
            TypeConstraint::Equality {
                lhs: var(1),
                rhs: string(),
                origin: ConstraintOrigin::Assignment,
            },
        ];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve().unwrap();

        assert_eq!(result.substitutions.get(&0), Some(&num()));
        assert_eq!(result.substitutions.get(&1), Some(&string()));
        assert_eq!(result.substitutions.len(), 2);
    }

    #[test]
    fn test_unify_conflict() {
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: var(0),
                rhs: num(),
                origin: ConstraintOrigin::Assignment,
            },
            TypeConstraint::Equality {
                lhs: var(0),
                rhs: string(),
                origin: ConstraintOrigin::Assignment,
            },
        ];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve();

        assert!(result.is_err());
        match result.unwrap_err() {
            TypeError::Mismatch { expected, found, .. } => {
                assert_eq!(expected, num());
                assert_eq!(found, string());
            }
            _ => panic!("Expected TypeError::Mismatch"),
        }
    }

    #[test]
    fn test_var_to_var_unification() {
        // α0 = α1, α1 = عدد → α0 resolves to عدد
        let constraints = vec![
            TypeConstraint::Equality {
                lhs: var(0),
                rhs: TypeTerm::Var(var(1)),
                origin: ConstraintOrigin::Assignment,
            },
            TypeConstraint::Equality {
                lhs: var(1),
                rhs: num(),
                origin: ConstraintOrigin::Assignment,
            },
        ];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve().unwrap();

        // After resolution, both should map to Number.
        assert_eq!(result.substitutions.get(&0), Some(&num()));
        assert_eq!(result.substitutions.get(&1), Some(&num()));
    }

    #[test]
    fn test_occurs_check() {
        // α0 = List<α0> → infinite type, should fail
        let list_alpha0 = TypeTerm::Compound(CompoundType::Named {
            name: "List".to_string(),
            args: vec![TypeTerm::Var(var(0))],
        });

        let constraints = vec![TypeConstraint::Equality {
            lhs: var(0),
            rhs: list_alpha0.clone(),
            origin: ConstraintOrigin::Assignment,
        }];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve();

        assert!(result.is_err());
        match result.unwrap_err() {
            TypeError::OccursCheck { var_id, .. } => {
                assert_eq!(var_id, 0);
            }
            _ => panic!("Expected TypeError::OccursCheck"),
        }
    }

    #[test]
    fn test_compound_type_unification() {
        // α0 = Function(α1, عدد), α1 = نص
        let func_type = TypeTerm::Compound(CompoundType::Function {
            params: vec![TypeTerm::Var(var(1))],
            ret: Box::new(num()),
        });

        let constraints = vec![
            TypeConstraint::Equality {
                lhs: var(0),
                rhs: func_type,
                origin: ConstraintOrigin::FunctionParameter,
            },
            TypeConstraint::Equality {
                lhs: var(1),
                rhs: string(),
                origin: ConstraintOrigin::Assignment,
            },
        ];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve().unwrap();

        // α0 should resolve to Function(نص, عدد).
        let expected = TypeTerm::Compound(CompoundType::Function {
            params: vec![string()],
            ret: Box::new(num()),
        });
        assert_eq!(result.substitutions.get(&0), Some(&expected));
    }

    #[test]
    fn test_trait_constraint_ignored_by_solver() {
        let constraints = vec![TypeConstraint::Trait {
            type_var: var(0),
            trait_name: "قابل_للطباعة".to_string(),
            origin: ConstraintOrigin::TraitBound,
        }];

        let mut solver = ConstraintSolver::new(constraints);
        let result = solver.solve().unwrap();

        // Trait constraints are not solved here — substitutions empty.
        assert!(result.substitutions.is_empty());
    }

    #[test]
    fn test_reset() {
        let constraints = vec![TypeConstraint::Equality {
            lhs: var(0),
            rhs: num(),
            origin: ConstraintOrigin::Assignment,
        }];

        let mut solver = ConstraintSolver::new(constraints);
        solver.solve().unwrap();

        solver.reset();

        assert_eq!(solver.get_substitutions().len(), 0);
    }

    #[test]
    fn test_unify_terms_direct() {
        let mut solver = ConstraintSolver::new(Vec::new());
        let a = TypeTerm::Var(var(0));
        let b = num();

        solver.unify_terms(&a, &b, &ConstraintOrigin::Assignment).unwrap();

        assert_eq!(solver.resolve_term(&a), num());
    }

    #[test]
    fn test_unify_terms_mismatch() {
        let mut solver = ConstraintSolver::new(Vec::new());
        let result = solver.unify_terms(&num(), &string(), &ConstraintOrigin::Assignment);
        assert!(result.is_err());
    }
}
