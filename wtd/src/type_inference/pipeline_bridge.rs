// ═══════════════════════════════════════════════════════════════════════
// C2.5 — Pipeline Bridge.
//
// Bridges the new Type Engine (C2.1-C2.4) into the compiler pipeline.
//   1. TypeTerm → ShahinType reverse conversion
//   2. Solution application to GenResult
//   3. Canonical semantic fact extraction for comparison
//   4. SemanticArena population from new engine results
//
// The bridge is intentionally lossy in one direction:
//   - TypeTerm → ShahinType: faithful (all compound types map)
//   - TypeTerm Unknown → ShahinType::Unknown (preserves error state)
//   - GenericParam → ShahinType::Generic (best-effort mapping)
// ═══════════════════════════════════════════════════════════════════════

use crate::semantic::ShahinType;
use crate::type_inference::constraint_gen::{FunctionSig, GenResult};
use crate::type_inference::constraint_solver::Solution;
use crate::type_inference::error::{CompoundType, PrimitiveType, TypeTerm, TypeVarKind};
use std::collections::HashMap;

// ── TypeTerm → ShahinType ─────────────────────────────────────────────

/// Convert a TypeTerm back to a ShahinType.
/// This is the reverse of `shahin_type_to_term()` in constraint_generator.rs.
pub fn term_to_shahin_type(term: &TypeTerm) -> ShahinType {
    match term {
        TypeTerm::Primitive(p) => match p {
            PrimitiveType::Number => ShahinType::Number,
            PrimitiveType::Float => ShahinType::Float,
            PrimitiveType::Int32 => ShahinType::Int32,
            PrimitiveType::Int64 => ShahinType::Int64,
            PrimitiveType::Float32 => ShahinType::Float32,
            PrimitiveType::Float64 => ShahinType::Float64,
            PrimitiveType::Boolean => ShahinType::Boolean,
            PrimitiveType::Char => ShahinType::Char,
            PrimitiveType::Byte => ShahinType::Byte,
            PrimitiveType::Str => ShahinType::Str,
            PrimitiveType::Void => ShahinType::Void,
        },
        TypeTerm::Var(TypeVarKind::InferenceVar(id)) => ShahinType::TypeVar(*id),
        TypeTerm::Var(TypeVarKind::GenericParam(id)) => {
            // GenericParam maps to TypeVar for now — best-effort.
            // During substitution these will be resolved to concrete types.
            ShahinType::TypeVar(*id)
        }
        TypeTerm::Var(TypeVarKind::LifetimeVar(_)) => ShahinType::Unknown,
        TypeTerm::Marker(name) => match name.as_str() {
            "Send" => ShahinType::Send,
            "Sync" => ShahinType::Sync,
            _ => ShahinType::Unknown,
        },
        TypeTerm::Compound(ct) => match ct {
            CompoundType::Function { params, ret } => {
                let param_types: Vec<ShahinType> = params.iter().map(term_to_shahin_type).collect();
                ShahinType::Function(param_types, Box::new(term_to_shahin_type(ret)))
            }
            CompoundType::UnsafeFunction { params, ret } => {
                let param_types = params.iter().map(term_to_shahin_type).collect();
                ShahinType::UnsafeFunction(param_types, Box::new(term_to_shahin_type(ret)))
            }
            CompoundType::Array { element, len } => {
                let len_expr = len.map(|l| {
                    crate::const_eval::ConstExpr::Literal(crate::const_eval::ConstValue::Int(
                        l as u64,
                    ))
                });
                ShahinType::Array(Box::new(term_to_shahin_type(element)), len_expr)
            }
            CompoundType::Reference { inner, mutable } => {
                ShahinType::Ref(Box::new(term_to_shahin_type(inner)), *mutable)
            }
            CompoundType::Optional(inner) => {
                ShahinType::Optional(Box::new(term_to_shahin_type(inner)))
            }
            CompoundType::Pointer(inner) => {
                ShahinType::Pointer(Box::new(term_to_shahin_type(inner)))
            }
            CompoundType::Named { name, args } => {
                if args.is_empty() {
                    ShahinType::Struct(name.clone(), vec![])
                } else {
                    let arg_types: Vec<ShahinType> = args.iter().map(term_to_shahin_type).collect();
                    ShahinType::Generic(name.clone(), arg_types)
                }
            }
            CompoundType::TraitObject(name) => ShahinType::TraitObject(name.clone()),
            CompoundType::Future(inner) => ShahinType::Future(Box::new(term_to_shahin_type(inner))),
            CompoundType::EnumVariant {
                enum_name,
                variant_name,
            } => ShahinType::EnumVariant(enum_name.clone(), variant_name.clone()),
            CompoundType::Region(inner) => ShahinType::Region(Box::new(term_to_shahin_type(inner))),
            CompoundType::NamedStruct { name, fields } => {
                let field_vec: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(n, t)| (n.clone(), term_to_shahin_type(t)))
                    .collect();
                ShahinType::Struct(name.clone(), field_vec)
            }
            CompoundType::NamedEnum { name, variants } => {
                let variant_vec: Vec<crate::semantic::EnumVariantInfo> = variants
                    .iter()
                    .map(|(vn, ts)| crate::semantic::EnumVariantInfo {
                        name: vn.clone(),
                        fields: ts.iter().map(|t| (None, term_to_shahin_type(t))).collect(),
                        discriminant: 0,
                    })
                    .collect();
                ShahinType::Enum(name.clone(), variant_vec)
            }
        },
        TypeTerm::Unknown => ShahinType::Unknown,
    }
}

// ── Solution Application ──────────────────────────────────────────────

/// Apply a Solution (substitution map) to a TypeTerm, fully resolving
/// all inference variables to their concrete types.
pub fn resolve_with_solution(term: &TypeTerm, solution: &Solution) -> TypeTerm {
    let resolved = term.apply_subst(&solution.substitutions);
    // Check if we resolved to a Var that is itself in the substitution.
    // Chain following: if the result is still a Var, check again.
    match &resolved {
        TypeTerm::Var(TypeVarKind::InferenceVar(id)) => {
            if let Some(concrete) = solution.substitutions.get(id) {
                resolve_with_solution(concrete, solution)
            } else {
                resolved
            }
        }
        TypeTerm::Var(TypeVarKind::GenericParam(id)) => {
            if let Some(concrete) = solution.substitutions.get(id) {
                resolve_with_solution(concrete, solution)
            } else {
                resolved
            }
        }
        _ => resolved,
    }
}

/// Resolve all types in a GenResult using a Solution.
/// Returns new maps with fully-resolved TypeTerms.
pub fn resolve_gen_result(result: &GenResult, solution: &Solution) -> ResolvedResult {
    let type_terms: HashMap<crate::intern::NodeId, TypeTerm> = result
        .inferred_types
        .iter()
        .map(|(&id, ty)| (id, resolve_with_solution(ty, solution)))
        .collect();

    let function_sigs: HashMap<String, FunctionSig> = result
        .function_sigs
        .iter()
        .map(|(name, sig)| {
            let resolved_params: Vec<TypeTerm> = sig
                .params
                .iter()
                .map(|p| resolve_with_solution(p, solution))
                .collect();
            let resolved_ret = resolve_with_solution(&sig.ret, solution);
            (
                name.clone(),
                FunctionSig {
                    params: resolved_params,
                    ret: resolved_ret,
                },
            )
        })
        .collect();

    let struct_fields: HashMap<String, Vec<(String, TypeTerm)>> = result
        .struct_fields
        .iter()
        .map(|(name, fields)| {
            let resolved_fields: Vec<(String, TypeTerm)> = fields
                .iter()
                .map(|(fname, fty)| (fname.clone(), resolve_with_solution(fty, solution)))
                .collect();
            (name.clone(), resolved_fields)
        })
        .collect();

    let enum_variants: HashMap<String, Vec<(String, Vec<TypeTerm>)>> = result
        .enum_variants
        .iter()
        .map(|(name, variants)| {
            let resolved_variants: Vec<(String, Vec<TypeTerm>)> = variants
                .iter()
                .map(|(vname, vfields)| {
                    let resolved_fields: Vec<TypeTerm> = vfields
                        .iter()
                        .map(|f| resolve_with_solution(f, solution))
                        .collect();
                    (vname.clone(), resolved_fields)
                })
                .collect();
            (name.clone(), resolved_variants)
        })
        .collect();

    // C2.6-A: Resolve variable types using the solution
    let variable_types: HashMap<crate::intern::NodeId, TypeTerm> = result
        .variable_types
        .iter()
        .map(|(&id, ty)| (id, resolve_with_solution(ty, solution)))
        .collect();

    ResolvedResult {
        type_terms,
        function_sigs,
        struct_fields,
        enum_variants,
        variable_names: result.variable_names.clone(),
        variable_types,
    }
}

/// A fully-resolved GenResult after applying the solution.
#[derive(Debug, Clone)]
pub struct ResolvedResult {
    pub type_terms: HashMap<crate::intern::NodeId, TypeTerm>,
    pub function_sigs: HashMap<String, FunctionSig>,
    pub struct_fields: HashMap<String, Vec<(String, TypeTerm)>>,
    pub enum_variants: HashMap<String, Vec<(String, Vec<TypeTerm>)>>,
    /// NodeId → variable name (for canonical identity, C2.6-A)
    pub variable_names: HashMap<crate::intern::NodeId, String>,
    /// NodeId → resolved type (for variable type facts)
    pub variable_types: HashMap<crate::intern::NodeId, TypeTerm>,
}

// ── Canonical Semantic Fact Extraction ────────────────────────────────

/// A canonical semantic fact extracted from either engine.
/// These are the comparison targets.
#[derive(Debug, Clone, PartialEq)]
pub enum CanonicalFact {
    /// A variable (let binding or parameter) has a specific type.
    VariableType { name: String, type_str: String },
    /// A function has a specific signature.
    FunctionSignature {
        name: String,
        param_types: Vec<String>,
        return_type: String,
    },
    /// A struct has specific fields.
    StructFields {
        name: String,
        fields: Vec<(String, String)>,
    },
    /// An enum has specific variants.
    EnumVariants {
        name: String,
        variants: Vec<(String, Vec<String>)>,
    },
    /// A type implements a trait.
    TraitImpl {
        type_name: String,
        trait_name: String,
    },
    /// A generic declaration (struct/function/enum) has specific type parameters.
    GenericParams { name: String, params: Vec<String> },
}

/// Normalize a TypeTerm to a canonical string for comparison.
pub fn normalize_type_str(term: &TypeTerm) -> String {
    match term {
        TypeTerm::Primitive(p) => format!("{:?}", p),
        TypeTerm::Var(v) => format!("Var({:?})", v),
        TypeTerm::Unknown => "Unknown".to_string(),
        TypeTerm::Compound(ct) => match ct {
            CompoundType::Function { params, ret } => {
                let param_strs: Vec<String> = params.iter().map(normalize_type_str).collect();
                format!(
                    "Fn({}) -> {}",
                    param_strs.join(", "),
                    normalize_type_str(ret)
                )
            }
            CompoundType::UnsafeFunction { params, ret } => {
                let param_strs: Vec<String> = params.iter().map(normalize_type_str).collect();
                format!(
                    "UnsafeFn({}) -> {}",
                    param_strs.join(", "),
                    normalize_type_str(ret)
                )
            }
            CompoundType::Array { element, len } => {
                let len_str = len.map(|l| l.to_string()).unwrap_or("_".to_string());
                format!("[{}; {}]", normalize_type_str(element), len_str)
            }
            CompoundType::Reference { inner, mutable } => {
                let m = if *mutable { "mut " } else { "" };
                format!("&{}{}", m, normalize_type_str(inner))
            }
            CompoundType::Optional(inner) => format!("{}?", normalize_type_str(inner)),
            CompoundType::Pointer(inner) => format!("*{}", normalize_type_str(inner)),
            CompoundType::Named { name, args } => {
                if args.is_empty() {
                    name.clone()
                } else {
                    let arg_strs: Vec<String> = args.iter().map(normalize_type_str).collect();
                    format!("{}<{}>", name, arg_strs.join(", "))
                }
            }
            CompoundType::TraitObject(name) => format!("dyn {}", name),
            CompoundType::Future(inner) => format!("Future<{}>", normalize_type_str(inner)),
            CompoundType::EnumVariant {
                enum_name,
                variant_name,
            } => {
                format!("{}::{}", enum_name, variant_name)
            }
            CompoundType::Region(inner) => format!("Region<{}>", normalize_type_str(inner)),
            CompoundType::NamedStruct { name, fields } => {
                if fields.is_empty() {
                    format!("struct {}", name)
                } else {
                    let fs: Vec<String> = fields
                        .iter()
                        .map(|(n, t)| format!("{}: {}", n, normalize_type_str(t)))
                        .collect();
                    format!("struct {} {{ {} }}", name, fs.join(", "))
                }
            }
            CompoundType::NamedEnum { name, variants } => {
                if variants.is_empty() {
                    format!("enum {}", name)
                } else {
                    let vs: Vec<String> = variants
                        .iter()
                        .map(|(vn, ts)| {
                            if ts.is_empty() {
                                vn.clone()
                            } else {
                                let ts_str: Vec<String> =
                                    ts.iter().map(normalize_type_str).collect();
                                format!("{}({})", vn, ts_str.join(", "))
                            }
                        })
                        .collect();
                    format!("enum {} {{ {} }}", name, vs.join(", "))
                }
            }
        },
        TypeTerm::Marker(name) => name.clone(),
    }
}

/// Extract canonical facts from a resolved new-engine result.
pub fn extract_new_facts(resolved: &ResolvedResult) -> Vec<CanonicalFact> {
    let mut facts = Vec::new();

    // C2.6-A: Variable types (from variable_names + variable_types)
    for (node_id, name) in &resolved.variable_names {
        if let Some(ty) = resolved.variable_types.get(node_id) {
            let type_str = normalize_type_str(ty);
            facts.push(CanonicalFact::VariableType {
                name: name.clone(),
                type_str,
            });
        }
    }

    // Function signatures
    for (name, sig) in &resolved.function_sigs {
        let param_types: Vec<String> = sig.params.iter().map(normalize_type_str).collect();
        let return_type = normalize_type_str(&sig.ret);
        facts.push(CanonicalFact::FunctionSignature {
            name: name.clone(),
            param_types,
            return_type,
        });
    }

    // Struct fields
    for (name, fields) in &resolved.struct_fields {
        let field_pairs: Vec<(String, String)> = fields
            .iter()
            .map(|(fname, fty)| (fname.clone(), normalize_type_str(fty)))
            .collect();
        facts.push(CanonicalFact::StructFields {
            name: name.clone(),
            fields: field_pairs,
        });
    }

    // Enum variants
    for (name, variants) in &resolved.enum_variants {
        let variant_pairs: Vec<(String, Vec<String>)> = variants
            .iter()
            .map(|(vname, vfields)| {
                let field_strs: Vec<String> = vfields.iter().map(normalize_type_str).collect();
                (vname.clone(), field_strs)
            })
            .collect();
        facts.push(CanonicalFact::EnumVariants {
            name: name.clone(),
            variants: variant_pairs,
        });
    }

    facts.sort_by(|a, b| format!("{:?}", a).cmp(&format!("{:?}", b)));
    facts
}

// ── Comparison Report ─────────────────────────────────────────────────

/// Classification of a difference.
/// C2.6 rule: NEVER auto-assign ExpectedDifference. Every classification
/// must be documented with a specific reason by the differential harness.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum DiffClassification {
    /// Unclassified — must be reviewed by the differential harness.
    /// The harness must classify this as one of: ExpectedDifference, BugNewEngine, BugOldEngine, Unsupported.
    Unclassified(String),
    /// Expected difference — reason must be documented:
    /// - "different_var_numbering" (inference vars numbered differently)
    /// - "new_engine_more_precise" (old returns Unknown, new resolves)
    /// - "architectural_difference" (intentional design difference)
    ExpectedDifference(String),
    /// Bug in the new engine.
    BugNewEngine(String),
    /// Bug in the old engine.
    BugOldEngine(String),
    /// Feature not yet supported by the new engine.
    Unsupported(String),
}

/// A single difference entry.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DiffEntry {
    pub fact: String,
    pub old_value: String,
    pub new_value: String,
    pub classification: DiffClassification,
}

/// Full comparison report.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ComparisonReport {
    pub diffs: Vec<DiffEntry>,
    pub same_count: usize,
    pub diff_count: usize,
}

impl ComparisonReport {
    pub fn new() -> Self {
        Self {
            diffs: Vec::new(),
            same_count: 0,
            diff_count: 0,
        }
    }

    pub fn add_same(&mut self) {
        self.same_count += 1;
    }

    pub fn add_diff(&mut self, fact: String, old: String, new: String, cls: DiffClassification) {
        self.diff_count += 1;
        self.diffs.push(DiffEntry {
            fact,
            old_value: old,
            new_value: new,
            classification: cls,
        });
    }

    /// Count how many diffs are bugs in the new engine.
    pub fn new_engine_bugs(&self) -> usize {
        self.diffs
            .iter()
            .filter(|d| matches!(d.classification, DiffClassification::BugNewEngine(_)))
            .count()
    }

    /// Count how many diffs are bugs in the old engine.
    pub fn old_engine_bugs(&self) -> usize {
        self.diffs
            .iter()
            .filter(|d| matches!(d.classification, DiffClassification::BugOldEngine(_)))
            .count()
    }
}

/// Compare canonical facts from both engines.
pub fn compare_facts(old_facts: &[CanonicalFact], new_facts: &[CanonicalFact]) -> ComparisonReport {
    let mut report = ComparisonReport::new();

    // Build lookup maps
    let old_map: HashMap<String, &CanonicalFact> =
        old_facts.iter().map(|f| (fact_key(f), f)).collect();
    let new_map: HashMap<String, &CanonicalFact> =
        new_facts.iter().map(|f| (fact_key(f), f)).collect();

    // Check all old facts against new
    for (key, old_fact) in &old_map {
        match new_map.get(key) {
            Some(new_fact) => {
                let old_val = fact_value(old_fact);
                let new_val = fact_value(new_fact);
                if old_val == new_val {
                    report.add_same();
                } else {
                    // Both have this fact but with different values — mark as Unclassified.
                    // The differential harness must classify with a documented reason.
                    report.add_diff(
                        key.clone(),
                        old_val,
                        new_val,
                        DiffClassification::Unclassified(
                            "engines disagree on this fact — requires classification".to_string(),
                        ),
                    );
                }
            }
            None => {
                // Old has it, new doesn't
                report.add_diff(
                    key.clone(),
                    fact_value(old_fact),
                    "MISSING".to_string(),
                    DiffClassification::Unsupported(
                        "new engine does not extract this fact".to_string(),
                    ),
                );
            }
        }
    }

    // Check for facts only in new engine
    for (key, new_fact) in &new_map {
        if !old_map.contains_key(key) {
            report.add_diff(
                key.clone(),
                "MISSING".to_string(),
                fact_value(new_fact),
                DiffClassification::Unclassified(
                    "fact exists in new engine but not in old — requires classification"
                        .to_string(),
                ),
            );
        }
    }

    report
}

fn fact_key(fact: &CanonicalFact) -> String {
    match fact {
        CanonicalFact::VariableType { name, .. } => format!("var:{}", name),
        CanonicalFact::FunctionSignature { name, .. } => format!("fn:{}", name),
        CanonicalFact::StructFields { name, .. } => format!("struct:{}", name),
        CanonicalFact::EnumVariants { name, .. } => format!("enum:{}", name),
        CanonicalFact::TraitImpl {
            type_name,
            trait_name,
        } => format!("trait:{}:{}", trait_name, type_name),
        CanonicalFact::GenericParams { name, .. } => format!("generic:{}", name),
    }
}

fn fact_value(fact: &CanonicalFact) -> String {
    format!("{:?}", fact)
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_term_to_shahin_primitives() {
        assert_eq!(
            term_to_shahin_type(&TypeTerm::Primitive(PrimitiveType::Number)),
            ShahinType::Number
        );
        assert_eq!(
            term_to_shahin_type(&TypeTerm::Primitive(PrimitiveType::Str)),
            ShahinType::Str
        );
        assert_eq!(
            term_to_shahin_type(&TypeTerm::Primitive(PrimitiveType::Boolean)),
            ShahinType::Boolean
        );
        assert_eq!(
            term_to_shahin_type(&TypeTerm::Primitive(PrimitiveType::Void)),
            ShahinType::Void
        );
    }

    #[test]
    fn test_term_to_shahin_function() {
        let fn_type = TypeTerm::Compound(CompoundType::Function {
            params: vec![
                TypeTerm::Primitive(PrimitiveType::Number),
                TypeTerm::Primitive(PrimitiveType::Str),
            ],
            ret: Box::new(TypeTerm::Primitive(PrimitiveType::Boolean)),
        });
        let shahin = term_to_shahin_type(&fn_type);
        assert_eq!(
            shahin,
            ShahinType::Function(
                vec![ShahinType::Number, ShahinType::Str],
                Box::new(ShahinType::Boolean),
            )
        );
    }

    #[test]
    fn test_unsafe_function_round_trip_preserves_calling_safety() {
        let ty =
            ShahinType::UnsafeFunction(vec![ShahinType::Number], Box::new(ShahinType::Boolean));

        let term = crate::type_inference::constraint_generator::shahin_type_to_term(&ty);

        assert!(matches!(
            &term,
            TypeTerm::Compound(CompoundType::UnsafeFunction { .. })
        ));
        assert_eq!(term_to_shahin_type(&term), ty);
        assert_ne!(normalize_type_str(&term), "Fn(Number) -> Boolean");
    }

    #[test]
    fn test_term_to_shahin_array() {
        let arr_type = TypeTerm::Compound(CompoundType::Array {
            element: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            len: Some(5),
        });
        let shahin = term_to_shahin_type(&arr_type);
        assert_eq!(
            shahin,
            ShahinType::Array(
                Box::new(ShahinType::Number),
                Some(crate::const_eval::ConstExpr::Literal(
                    crate::const_eval::ConstValue::Int(5)
                ))
            )
        );
    }

    #[test]
    fn test_term_to_shahin_named_no_args() {
        let named = TypeTerm::Compound(CompoundType::Named {
            name: "نقطة".to_string(),
            args: vec![],
        });
        let shahin = term_to_shahin_type(&named);
        assert_eq!(shahin, ShahinType::Struct("نقطة".to_string(), vec![]));
    }

    #[test]
    fn test_term_to_shahin_named_with_args() {
        let named = TypeTerm::Compound(CompoundType::Named {
            name: "قائمة".to_string(),
            args: vec![TypeTerm::Primitive(PrimitiveType::Number)],
        });
        let shahin = term_to_shahin_type(&named);
        assert_eq!(
            shahin,
            ShahinType::Generic("قائمة".to_string(), vec![ShahinType::Number])
        );
    }

    #[test]
    fn test_term_to_shahin_reference() {
        let ref_type = TypeTerm::Compound(CompoundType::Reference {
            inner: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            mutable: true,
        });
        assert_eq!(
            term_to_shahin_type(&ref_type),
            ShahinType::Ref(Box::new(ShahinType::Number), true)
        );
    }

    #[test]
    fn test_term_to_shahin_optional() {
        let opt = TypeTerm::Compound(CompoundType::Optional(Box::new(TypeTerm::Primitive(
            PrimitiveType::Str,
        ))));
        assert_eq!(
            term_to_shahin_type(&opt),
            ShahinType::Optional(Box::new(ShahinType::Str))
        );
    }

    #[test]
    fn test_term_to_shahin_unknown() {
        assert_eq!(term_to_shahin_type(&TypeTerm::Unknown), ShahinType::Unknown);
    }

    #[test]
    fn test_roundtrip_primitives() {
        use crate::type_inference::constraint_generator::shahin_type_to_term;
        for ty in &[
            ShahinType::Number,
            ShahinType::Str,
            ShahinType::Boolean,
            ShahinType::Void,
        ] {
            let term = shahin_type_to_term(ty);
            let back = term_to_shahin_type(&term);
            assert_eq!(&back, ty, "roundtrip failed for {:?}", ty);
        }
    }

    #[test]
    fn test_roundtrip_function() {
        use crate::type_inference::constraint_generator::shahin_type_to_term;
        let original = ShahinType::Function(
            vec![ShahinType::Number, ShahinType::Str],
            Box::new(ShahinType::Boolean),
        );
        let term = shahin_type_to_term(&original);
        let back = term_to_shahin_type(&term);
        assert_eq!(back, original);
    }

    #[test]
    fn test_normalize_type_str() {
        assert_eq!(
            normalize_type_str(&TypeTerm::Primitive(PrimitiveType::Number)),
            "Number"
        );
        assert_eq!(
            normalize_type_str(&TypeTerm::Compound(CompoundType::Named {
                name: "قائمة".to_string(),
                args: vec![TypeTerm::Primitive(PrimitiveType::Number)],
            })),
            "قائمة<Number>"
        );
    }

    #[test]
    fn test_comparison_same() {
        let facts = vec![CanonicalFact::FunctionSignature {
            name: "ف".to_string(),
            param_types: vec!["Number".to_string()],
            return_type: "Number".to_string(),
        }];
        let report = compare_facts(&facts, &facts);
        assert_eq!(report.same_count, 1);
        assert_eq!(report.diff_count, 0);
    }

    #[test]
    fn test_comparison_diff() {
        let old = vec![CanonicalFact::FunctionSignature {
            name: "ف".to_string(),
            param_types: vec!["Number".to_string()],
            return_type: "Number".to_string(),
        }];
        let new = vec![CanonicalFact::FunctionSignature {
            name: "ف".to_string(),
            param_types: vec!["Number".to_string()],
            return_type: "Str".to_string(),
        }];
        let report = compare_facts(&old, &new);
        assert_eq!(report.same_count, 0);
        assert_eq!(report.diff_count, 1);
    }
}
