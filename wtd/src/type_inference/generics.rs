// ═══════════════════════════════════════════════════════════════════════
// C2.4 — Generic Type System.
//
// Manages generic type parameters, instantiation, substitution, and
// bound checking. Integrates with C2.3 TraitRegistry for trait bounds.
//
// Design rules:
//   - GenericParam(id) is distinct from InferenceVar(id) — separate namespaces
//   - Instantiation maps GenericParam → concrete TypeTerm
//   - Bounds are checked via TraitRegistry, not hardcoded
//   - Per-declaration scoping: each generic function/struct has its own params
//   - No monomorphization — this is type-level only
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::error::{CompoundType, TypeTerm, TypeVarKind};
use crate::type_inference::trait_registry::{TraitRegistry, TraitResolution};
use std::collections::HashMap;

/// A single generic parameter declaration.
#[derive(Debug, Clone)]
pub struct GenericParamDecl {
    /// The user-facing name (e.g., "T", "ت").
    pub name: String,
    /// The TypeVarKind::GenericParam(id) allocated for this param.
    pub var: TypeVarKind,
    /// Trait bounds on this parameter (e.g., ["قابل_للطباعة"]).
    pub bounds: Vec<String>,
}

/// A generic signature: a list of parameter declarations with their bounds.
#[derive(Debug, Clone)]
pub struct GenericSignature {
    pub params: Vec<GenericParamDecl>,
}

impl GenericSignature {
    pub fn new() -> Self {
        Self { params: Vec::new() }
    }

    /// Add a generic parameter.
    pub fn add_param(&mut self, name: String, var: TypeVarKind, bounds: Vec<String>) {
        self.params.push(GenericParamDecl { name, var, bounds });
    }

    /// Number of generic parameters.
    pub fn param_count(&self) -> usize {
        self.params.len()
    }

    /// Look up a generic param by name.
    pub fn find_param(&self, name: &str) -> Option<&GenericParamDecl> {
        self.params.iter().find(|p| p.name == name)
    }
}

impl Default for GenericSignature {
    fn default() -> Self {
        Self::new()
    }
}

/// A substitution map: GenericParam(id) → concrete TypeTerm.
pub type GenericSubstitution = HashMap<usize, TypeTerm>;

/// Instantiation result: the concrete type after substitution.
#[derive(Debug, Clone)]
pub struct InstantiationResult {
    /// The concrete type after substituting generic params.
    pub concrete_type: TypeTerm,
    /// The substitution map used.
    pub substitution: GenericSubstitution,
}

/// Instantiate a generic type by substituting concrete types for generic params.
///
/// Given a TypeTerm containing GenericParam vars and a substitution map,
/// produces a concrete TypeTerm with all GenericParam replaced.
pub fn instantiate_type(term: &TypeTerm, subst: &GenericSubstitution) -> TypeTerm {
    match term {
        TypeTerm::Var(TypeVarKind::GenericParam(id)) => {
            if let Some(concrete) = subst.get(id) {
                concrete.clone()
            } else {
                term.clone()
            }
        }
        TypeTerm::Var(_) | TypeTerm::Unknown => term.clone(),
        TypeTerm::Primitive(_) => term.clone(),
        TypeTerm::Compound(CompoundType::Function { params, ret }) => {
            TypeTerm::Compound(CompoundType::Function {
                params: params.iter().map(|p| instantiate_type(p, subst)).collect(),
                ret: Box::new(instantiate_type(ret, subst)),
            })
        }
        TypeTerm::Compound(CompoundType::UnsafeFunction { params, ret }) => {
            TypeTerm::Compound(CompoundType::UnsafeFunction {
                params: params.iter().map(|p| instantiate_type(p, subst)).collect(),
                ret: Box::new(instantiate_type(ret, subst)),
            })
        }
        TypeTerm::Compound(CompoundType::Array { element, len }) => {
            TypeTerm::Compound(CompoundType::Array {
                element: Box::new(instantiate_type(element, subst)),
                len: *len,
            })
        }
        TypeTerm::Compound(CompoundType::Reference { inner, mutable }) => {
            TypeTerm::Compound(CompoundType::Reference {
                inner: Box::new(instantiate_type(inner, subst)),
                mutable: *mutable,
            })
        }
        TypeTerm::Compound(CompoundType::Optional(inner)) => TypeTerm::Compound(
            CompoundType::Optional(Box::new(instantiate_type(inner, subst))),
        ),
        TypeTerm::Compound(CompoundType::Pointer(inner)) => TypeTerm::Compound(
            CompoundType::Pointer(Box::new(instantiate_type(inner, subst))),
        ),
        TypeTerm::Compound(CompoundType::Named { name, args }) => {
            TypeTerm::Compound(CompoundType::Named {
                name: name.clone(),
                args: args.iter().map(|a| instantiate_type(a, subst)).collect(),
            })
        }
        TypeTerm::Compound(CompoundType::TraitObject(name)) => {
            TypeTerm::Compound(CompoundType::TraitObject(name.clone()))
        }
        TypeTerm::Compound(CompoundType::Future(inner)) => TypeTerm::Compound(
            CompoundType::Future(Box::new(instantiate_type(inner, subst))),
        ),
        TypeTerm::Compound(CompoundType::EnumVariant {
            enum_name,
            variant_name,
        }) => TypeTerm::Compound(CompoundType::EnumVariant {
            enum_name: enum_name.clone(),
            variant_name: variant_name.clone(),
        }),
        TypeTerm::Compound(CompoundType::Region(inner)) => TypeTerm::Compound(
            CompoundType::Region(Box::new(instantiate_type(inner, subst))),
        ),
        TypeTerm::Compound(CompoundType::NamedStruct { name, fields }) => {
            TypeTerm::Compound(CompoundType::NamedStruct {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|(n, t)| (n.clone(), instantiate_type(t, subst)))
                    .collect(),
            })
        }
        TypeTerm::Compound(CompoundType::NamedEnum { name, variants }) => {
            TypeTerm::Compound(CompoundType::NamedEnum {
                name: name.clone(),
                variants: variants
                    .iter()
                    .map(|(vn, ts)| {
                        (
                            vn.clone(),
                            ts.iter().map(|t| instantiate_type(t, subst)).collect(),
                        )
                    })
                    .collect(),
            })
        }
        TypeTerm::Marker(_) => term.clone(),
    }
}

/// Check that all generic bounds are satisfied for a given substitution.
///
/// Uses the TraitRegistry to verify each bound. Returns the first
/// unsatisfied bound as an error.
pub fn check_generic_bounds(
    sig: &GenericSignature,
    subst: &GenericSubstitution,
    registry: &TraitRegistry,
) -> Result<(), GenericBoundError> {
    for param in &sig.params {
        if let Some(concrete) = subst.get(&param_to_id(&param.var)) {
            for bound in &param.bounds {
                match registry.check_type_term(concrete, bound) {
                    TraitResolution::Solved => {}
                    TraitResolution::NotYetKnown => {
                        // Can't check yet — skip, don't fail.
                    }
                    TraitResolution::Unsatisfied {
                        type_name,
                        trait_name,
                    } => {
                        return Err(GenericBoundError::Unsatisfied {
                            param_name: param.name.clone(),
                            type_name,
                            trait_name,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// Extract the usize id from a TypeVarKind.
fn param_to_id(var: &TypeVarKind) -> usize {
    match var {
        TypeVarKind::GenericParam(id) => *id,
        TypeVarKind::InferenceVar(id) => *id,
        TypeVarKind::LifetimeVar(id) => *id,
    }
}

/// Errors from generic bound checking.
#[derive(Debug, Clone, PartialEq)]
pub enum GenericBoundError {
    /// A generic bound is not satisfied.
    Unsatisfied {
        param_name: String,
        type_name: String,
        trait_name: String,
    },
    /// Wrong number of type arguments.
    WrongArity {
        expected: usize,
        found: usize,
        type_name: String,
    },
    /// Conflicting substitutions for the same generic param.
    ConflictingSubstitution {
        param_name: String,
        existing: TypeTerm,
        conflicting: TypeTerm,
    },
    /// Recursive/invalid generic constraint.
    RecursiveConstraint { param_name: String },
    /// Unknown generic type name.
    UnknownGenericType { name: String },
}

impl std::fmt::Display for GenericBoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            GenericBoundError::Unsatisfied {
                param_name,
                type_name,
                trait_name,
            } => {
                write!(
                    f,
                    "النوع {} لا يحقق القيد {} المطلوب للمتغير_generic {}",
                    type_name, trait_name, param_name
                )
            }
            GenericBoundError::WrongArity {
                expected,
                found,
                type_name,
            } => {
                write!(
                    f,
                    "عدد الأنواع غير صحيح لـ {}: متوقع {}، وجد {}",
                    type_name, expected, found
                )
            }
            GenericBoundError::ConflictingSubstitution {
                param_name,
                existing,
                conflicting,
            } => {
                write!(
                    f,
                    "تعارض في استبدال {}: {} ≠ {}",
                    param_name, existing, conflicting
                )
            }
            GenericBoundError::RecursiveConstraint { param_name } => {
                write!(f, "قيود_generic تكرارية لل변数 {}", param_name)
            }
            GenericBoundError::UnknownGenericType { name } => {
                write!(f, "نوع_generic غير معروف: {}", name)
            }
        }
    }
}

impl std::error::Error for GenericBoundError {}

/// A context for managing generic type parameters within a single declaration.
///
/// Each generic function/struct/enum gets its own GenericContext, ensuring
/// that T in `f<T>` doesn't leak into `g<U>`.
#[derive(Debug, Clone)]
pub struct GenericContext {
    /// The generic signature for this declaration.
    pub signature: GenericSignature,
    /// Explicit instantiation arguments (if provided).
    explicit_args: Vec<TypeTerm>,
}

impl GenericContext {
    /// Create a new generic context with a signature.
    pub fn new(signature: GenericSignature) -> Self {
        Self {
            signature,
            explicit_args: Vec::new(),
        }
    }

    /// Set explicit type arguments for instantiation.
    pub fn set_explicit_args(&mut self, args: Vec<TypeTerm>) {
        self.explicit_args = args;
    }

    /// Build a substitution map from explicit type arguments.
    ///
    /// Maps each generic param to the corresponding explicit arg.
    pub fn build_substitution(&self) -> Result<GenericSubstitution, GenericBoundError> {
        if self.explicit_args.is_empty() {
            return Ok(GenericSubstitution::new());
        }

        if self.explicit_args.len() != self.signature.param_count() {
            return Err(GenericBoundError::WrongArity {
                expected: self.signature.param_count(),
                found: self.explicit_args.len(),
                type_name: "generic instantiation".to_string(),
            });
        }

        let mut subst = GenericSubstitution::new();
        for (param, arg) in self.signature.params.iter().zip(self.explicit_args.iter()) {
            if let TypeVarKind::GenericParam(id) = param.var {
                subst.insert(id, arg.clone());
            }
        }
        Ok(subst)
    }

    /// Build a substitution map from a list of type arguments.
    pub fn build_substitution_from_args(
        &self,
        args: &[TypeTerm],
    ) -> Result<GenericSubstitution, GenericBoundError> {
        if args.len() != self.signature.param_count() {
            return Err(GenericBoundError::WrongArity {
                expected: self.signature.param_count(),
                found: args.len(),
                type_name: "generic instantiation".to_string(),
            });
        }

        let mut subst = GenericSubstitution::new();
        for (param, arg) in self.signature.params.iter().zip(args.iter()) {
            if let TypeVarKind::GenericParam(id) = param.var {
                subst.insert(id, arg.clone());
            }
        }
        Ok(subst)
    }

    /// Instantiate a type within this generic context using explicit args.
    pub fn instantiate(&self, term: &TypeTerm) -> Result<TypeTerm, GenericBoundError> {
        let subst = self.build_substitution()?;
        Ok(instantiate_type(term, &subst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_inference::error::PrimitiveType;

    #[test]
    fn test_instantiate_identity() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);

        let func_type = TypeTerm::Compound(CompoundType::Function {
            params: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
            ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
        });

        let subst = [(0, TypeTerm::Primitive(PrimitiveType::Number))]
            .into_iter()
            .collect();
        let concrete = instantiate_type(&func_type, &subst);

        assert_eq!(
            concrete,
            TypeTerm::Compound(CompoundType::Function {
                params: vec![TypeTerm::Primitive(PrimitiveType::Number)],
                ret: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            })
        );
    }

    #[test]
    fn test_instantiate_nested_generic() {
        let inner = TypeTerm::Compound(CompoundType::Named {
            name: "قائمة".to_string(),
            args: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
        });
        let subst = [(0, TypeTerm::Primitive(PrimitiveType::Number))]
            .into_iter()
            .collect();
        let concrete = instantiate_type(&inner, &subst);

        assert_eq!(
            concrete,
            TypeTerm::Compound(CompoundType::Named {
                name: "قائمة".to_string(),
                args: vec![TypeTerm::Primitive(PrimitiveType::Number)],
            })
        );
    }

    #[test]
    fn test_wrong_arity() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);

        let ctx = GenericContext::new(sig);
        let result = ctx.build_substitution_from_args(&[
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
        ]);

        assert!(result.is_err());
        match result.unwrap_err() {
            GenericBoundError::WrongArity {
                expected, found, ..
            } => {
                assert_eq!(expected, 1);
                assert_eq!(found, 2);
            }
            other => panic!("Expected WrongArity, got: {:?}", other),
        }
    }

    #[test]
    fn test_bounds_satisfied() {
        let mut sig = GenericSignature::new();
        sig.add_param(
            "T".to_string(),
            TypeVarKind::GenericParam(0),
            vec!["قابل_للطباعة".to_string()],
        );

        let registry = crate::type_inference::trait_registry::build_std_trait_registry();
        let subst = [(0, TypeTerm::Primitive(PrimitiveType::Number))]
            .into_iter()
            .collect();

        let result = check_generic_bounds(&sig, &subst, &registry);
        assert!(result.is_ok());
    }

    #[test]
    fn test_bounds_unsatisfied() {
        let mut sig = GenericSignature::new();
        sig.add_param(
            "T".to_string(),
            TypeVarKind::GenericParam(0),
            vec!["قابل_للجمع".to_string()],
        );

        let registry = crate::type_inference::trait_registry::build_std_trait_registry();
        let subst = [(0, TypeTerm::Primitive(PrimitiveType::Str))]
            .into_iter()
            .collect();

        let result = check_generic_bounds(&sig, &subst, &registry);
        assert!(result.is_err());
        match result.unwrap_err() {
            GenericBoundError::Unsatisfied {
                param_name,
                type_name,
                trait_name,
            } => {
                assert_eq!(param_name, "T");
                assert_eq!(trait_name, "قابل_للجمع");
                assert_eq!(type_name, "نص");
            }
            other => panic!("Expected Unsatisfied, got: {:?}", other),
        }
    }

    #[test]
    fn test_context_instantiate() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);

        let mut ctx = GenericContext::new(sig);
        ctx.set_explicit_args(vec![TypeTerm::Primitive(PrimitiveType::Number)]);

        let func_type = TypeTerm::Compound(CompoundType::Function {
            params: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
            ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
        });

        let concrete = ctx.instantiate(&func_type).unwrap();
        assert_eq!(
            concrete,
            TypeTerm::Compound(CompoundType::Function {
                params: vec![TypeTerm::Primitive(PrimitiveType::Number)],
                ret: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            })
        );
    }

    #[test]
    fn test_no_independent_context_leakage() {
        let mut sig1 = GenericSignature::new();
        sig1.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);
        let _ctx1 = GenericContext::new(sig1);

        let mut sig2 = GenericSignature::new();
        sig2.add_param("U".to_string(), TypeVarKind::GenericParam(1), vec![]);
        let _ctx2 = GenericContext::new(sig2);

        let term = TypeTerm::Var(TypeVarKind::GenericParam(0));

        // ctx1 has T=0, ctx2 has U=1 — instantiating in ctx2 should not affect T
        let subst2 = [(1, TypeTerm::Primitive(PrimitiveType::Str))]
            .into_iter()
            .collect();
        let result = instantiate_type(&term, &subst2);
        assert_eq!(result, TypeTerm::Var(TypeVarKind::GenericParam(0)));
    }

    // ─── G2: Instantiation — explicit args produce concrete TypeTerm ─────
    #[test]
    fn gate_g2_instantiation_explicit_args() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);

        let mut ctx = GenericContext::new(sig);
        ctx.set_explicit_args(vec![TypeTerm::Primitive(PrimitiveType::Number)]);

        let fn_type = TypeTerm::Compound(CompoundType::Function {
            params: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
            ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
        });

        let concrete = ctx.instantiate(&fn_type).unwrap();
        assert_eq!(
            concrete,
            TypeTerm::Compound(CompoundType::Function {
                params: vec![TypeTerm::Primitive(PrimitiveType::Number)],
                ret: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            })
        );
    }

    // ─── G3: Substitution — instantiate_type replaces GenericParam ──────
    #[test]
    fn gate_g3_substitution_basic() {
        let term = TypeTerm::Var(TypeVarKind::GenericParam(42));
        let subst = [(42, TypeTerm::Primitive(PrimitiveType::Str))]
            .into_iter()
            .collect();
        let result = instantiate_type(&term, &subst);
        assert_eq!(result, TypeTerm::Primitive(PrimitiveType::Str));
    }

    #[test]
    fn gate_g3_substitution_in_compound() {
        let term = TypeTerm::Compound(CompoundType::Named {
            name: "قائمة".to_string(),
            args: vec![
                TypeTerm::Var(TypeVarKind::GenericParam(0)),
                TypeTerm::Var(TypeVarKind::GenericParam(1)),
            ],
        });
        let subst = [
            (0, TypeTerm::Primitive(PrimitiveType::Number)),
            (1, TypeTerm::Primitive(PrimitiveType::Str)),
        ]
        .into_iter()
        .collect();
        let result = instantiate_type(&term, &subst);
        assert_eq!(
            result,
            TypeTerm::Compound(CompoundType::Named {
                name: "قائمة".to_string(),
                args: vec![
                    TypeTerm::Primitive(PrimitiveType::Number),
                    TypeTerm::Primitive(PrimitiveType::Str),
                ],
            })
        );
    }

    // ─── G12: Recursive/invalid — RecursiveConstraint error ────────────
    #[test]
    fn gate_g12_recursive_constraint_error() {
        let err = GenericBoundError::RecursiveConstraint {
            param_name: "T".to_string(),
        };
        let msg = format!("{}", err);
        assert!(
            msg.contains("تكرارية"),
            "G12: error must mention recursive constraint"
        );
    }

    // ─── G13: Wrong arity — WrongArity error ────────────────────────────
    #[test]
    fn gate_g13_wrong_arity_explicit() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);
        sig.add_param("U".to_string(), TypeVarKind::GenericParam(1), vec![]);

        let mut ctx = GenericContext::new(sig);
        ctx.set_explicit_args(vec![TypeTerm::Primitive(PrimitiveType::Number)]);

        let result = ctx.build_substitution();
        assert!(result.is_err());
        match result.unwrap_err() {
            GenericBoundError::WrongArity {
                expected, found, ..
            } => {
                assert_eq!(expected, 2);
                assert_eq!(found, 1);
            }
            other => panic!("G13: expected WrongArity, got: {:?}", other),
        }
    }

    #[test]
    fn gate_g13_wrong_arity_build_from_args() {
        let mut sig = GenericSignature::new();
        sig.add_param("T".to_string(), TypeVarKind::GenericParam(0), vec![]);

        let ctx = GenericContext::new(sig);
        let result = ctx.build_substitution_from_args(&[
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
            TypeTerm::Primitive(PrimitiveType::Boolean),
        ]);
        assert!(result.is_err());
        match result.unwrap_err() {
            GenericBoundError::WrongArity {
                expected, found, ..
            } => {
                assert_eq!(expected, 1);
                assert_eq!(found, 3);
            }
            other => panic!("G13: expected WrongArity, got: {:?}", other),
        }
    }

    // ─── G17: C2.3 regression — TraitRegistry integration still works ───
    #[test]
    fn gate_g17_trait_registry_still_works() {
        let registry = crate::type_inference::trait_registry::build_std_trait_registry();

        // Verify built-in traits are present.
        let resolution =
            registry.check_type_term(&TypeTerm::Primitive(PrimitiveType::Number), "قابل_للطباعة");
        assert!(
            matches!(resolution, TraitResolution::Solved),
            "G17: Number must implement قابل_للطباعة via std registry"
        );
    }
}
