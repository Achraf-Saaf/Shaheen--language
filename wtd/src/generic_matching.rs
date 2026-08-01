// I9.3 Stage 4.1 — Pattern Representation
//
// This module defines the type pattern representation for generic impl matching.
// It provides a structured way to represent generic patterns like:
// - ت (type variable)
// - قائمة<ت> (generic with type variable)
// - مصفوفة<ت> (array with type variable)
// - خريطة<مفتاح, قيمة> (generic with multiple type variables)
//
// The goal is to enable unification between patterns and concrete types,
// producing substitutions like: ت = عدد

use std::fmt;

/// Represents a type pattern in generic impl declarations.
/// This is the structural representation used for unification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PatternType {
    /// A concrete type (e.g., Number, String, MyStruct)
    Concrete(String),
    
    /// A type variable (e.g., ت, ن, م)
    TypeVariable(String),
    
    /// A generic type with parameters (e.g., قائمة<ت>, خريطة<مفتاح, قيمة>)
    Generic {
        base: String,
        args: Vec<PatternType>,
    },
    
    /// An array type with element type and optional size (e.g., مصفوفة<ت>, مصفوفة<ت, 32>)
    Array {
        element: Box<PatternType>,
        size: Option<PatternSize>,
    },
}

/// Represents the size dimension in array patterns.
/// Supports both variable sizes (for const generics) and literal sizes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PatternSize {
    /// A literal size (e.g., 32)
    Literal(u64),
    
    /// A const generic variable (e.g., ن)
    Variable(String),
}

/// Represents a substitution mapping type variables to concrete types.
/// Produced by unification: e.g., { ت = Number, ن = 32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Substitution {
    mappings: Vec<(String, PatternType)>,
}

impl Substitution {
    /// Create a new empty substitution.
    pub fn new() -> Self {
        Self { mappings: Vec::new() }
    }
    
    /// Add a mapping from a type variable to a pattern type.
    pub fn add(&mut self, var: String, pattern: PatternType) {
        self.mappings.push((var, pattern));
    }
    
    /// Look up a type variable in the substitution.
    pub fn get(&self, var: &str) -> Option<&PatternType> {
        self.mappings.iter().find(|(k, _)| k == var).map(|(_, v)| v)
    }
    
    /// Check if the substitution is empty.
    pub fn is_empty(&self) -> bool {
        self.mappings.is_empty()
    }
    
    /// Get the number of mappings in the substitution.
    pub fn len(&self) -> usize {
        self.mappings.len()
    }
    
    /// Merge another substitution into this one.
    /// Returns error if there are conflicting mappings.
    pub fn merge(&mut self, other: Substitution) -> Result<(), String> {
        for (var, pattern) in other.mappings {
            if let Some(existing) = self.get(&var) {
                if existing != &pattern {
                    return Err(format!("Conflicting substitution for {}: {:?} vs {:?}", var, existing, pattern));
                }
            } else {
                self.add(var, pattern);
            }
        }
        Ok(())
    }
}

impl Default for Substitution {
    fn default() -> Self {
        Self::new()
    }
}

/// I9.3 Stage 4.2 — Unification Engine
///
/// Attempts to unify a pattern type with a concrete type.
/// Returns a substitution if unification succeeds, or an error if it fails.
///
/// Examples:
/// - unify(ت, عدد) → { ت = عدد }
/// - unify(قائمة<ت>, قائمة<عدد>) → { ت = عدد }
/// - unify(مصفوفة<ت>, مصفوفة<عدد>) → { ت = عدد }
/// - unify(خريطة<مفتاح, قيمة>, خريطة<نص, عدد>) → { مفتاح = نص, قيمة = عدد }
pub fn unify(pattern: &PatternType, concrete: &PatternType) -> Result<Substitution, String> {
    let mut substitution = Substitution::new();
    unify_with_substitution(pattern, concrete, &mut substitution)?;
    Ok(substitution)
}

/// Internal unification function that accumulates substitutions.
fn unify_with_substitution(
    pattern: &PatternType,
    concrete: &PatternType,
    substitution: &mut Substitution,
) -> Result<(), String> {
    match (pattern, concrete) {
        // Case 1: Type variable unifies with anything
        (PatternType::TypeVariable(var), _) => {
            if let Some(existing) = substitution.get(var) {
                // Variable already bound - check consistency
                if existing != concrete {
                    return Err(format!(
                        "Type variable {} already bound to {:?}, cannot unify with {:?}",
                        var, existing, concrete
                    ));
                }
            } else {
                // Bind the variable
                substitution.add(var.clone(), concrete.clone());
            }
            Ok(())
        }
        
        // Case 2: Concrete types must match exactly
        (PatternType::Concrete(p_name), PatternType::Concrete(c_name)) => {
            if p_name == c_name {
                Ok(())
            } else {
                Err(format!(
                    "Concrete types do not match: {} vs {}",
                    p_name, c_name
                ))
            }
        }
        
        // Case 3: Generic types - unify base and arguments recursively
        (PatternType::Generic { base: p_base, args: p_args }, 
         PatternType::Generic { base: c_base, args: c_args }) => {
            if p_base != c_base {
                return Err(format!(
                    "Generic base types do not match: {} vs {}",
                    p_base, c_base
                ));
            }
            if p_args.len() != c_args.len() {
                return Err(format!(
                    "Generic arity mismatch: {} has {} args, {} has {} args",
                    p_base, p_args.len(), c_base, c_args.len()
                ));
            }
            // Unify each argument pair
            for (p_arg, c_arg) in p_args.iter().zip(c_args.iter()) {
                unify_with_substitution(p_arg, c_arg, substitution)?;
            }
            Ok(())
        }
        
        // Case 4: Array types - unify element and size
        (PatternType::Array { element: p_elem, size: p_size }, 
         PatternType::Array { element: c_elem, size: c_size }) => {
            // Unify element types
            unify_with_substitution(p_elem, c_elem, substitution)?;
            
            // Unify sizes
            match (p_size, c_size) {
                (None, None) => Ok(()),
                (Some(ps), Some(cs)) => unify_sizes(ps, cs, substitution),
                (Some(_), None) | (None, Some(_)) => {
                    Err("Array size mismatch: one has size, other doesn't".to_string())
                }
            }
        }
        
        // Case 5: Mismatched type constructors
        _ => Err(format!(
            "Cannot unify {:?} with {:?} - different type constructors",
            pattern, concrete
        )),
    }
}

/// Unify array size patterns.
fn unify_sizes(
    pattern: &PatternSize,
    concrete: &PatternSize,
    substitution: &mut Substitution,
) -> Result<(), String> {
    match (pattern, concrete) {
        (PatternSize::Literal(p_lit), PatternSize::Literal(c_lit)) => {
            if p_lit == c_lit {
                Ok(())
            } else {
                Err(format!("Size literals do not match: {} vs {}", p_lit, c_lit))
            }
        }
        (PatternSize::Variable(var), PatternSize::Literal(c_lit)) => {
            // Bind the size variable to the literal
            if let Some(existing) = substitution.get(var) {
                // Check if existing binding matches
                match existing {
                    PatternType::Concrete(s) if s == &c_lit.to_string() => Ok(()),
                    _ => Err(format!(
                        "Size variable {} already bound to {:?}, cannot unify with literal {}",
                        var, existing, c_lit
                    )),
                }
            } else {
                substitution.add(var.clone(), PatternType::Concrete(c_lit.to_string()));
                Ok(())
            }
        }
        (PatternSize::Variable(_), PatternSize::Variable(_)) => {
            // Both are variables - this is a more complex case
            // For now, we'll require them to be the same variable
            if pattern == concrete {
                Ok(())
            } else {
                Err("Cannot unify two different size variables without more context".to_string())
            }
        }
        (PatternSize::Literal(_), PatternSize::Variable(_)) => {
            // Pattern is literal but concrete is variable - this is a mismatch
            // (pattern is the generic impl, concrete is the actual type)
            Err("Cannot unify literal size with variable size in this direction".to_string())
        }
    }
}

impl fmt::Display for PatternType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PatternType::Concrete(name) => write!(f, "{}", name),
            PatternType::TypeVariable(var) => write!(f, "{}", var),
            PatternType::Generic { base, args } => {
                write!(f, "{}<", base)?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", arg)?;
                }
                write!(f, ">")
            }
            PatternType::Array { element, size } => {
                write!(f, "مصفوفة<{}>", element)?;
                if let Some(s) = size {
                    write!(f, ", {}", s)?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for PatternSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PatternSize::Literal(n) => write!(f, "{}", n),
            PatternSize::Variable(var) => write!(f, "{}", var),
        }
    }
}

/// I9.3 Stage 4.3 — Bound Checking
///
/// After unification produces a substitution, verify that the concrete types
/// satisfy the trait bounds specified in the generic impl.
///
/// Example:
/// - impl<T: Display> Trait for List<T>
/// - Unification: T = Number
/// - Bound check: Does Number implement Display?
///
/// This is separate from unification to maintain the architectural separation:
/// Match → Substitution → Verify Bounds → Rank

/// Represents a trait bound on a type variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraitBound {
    /// The type variable being constrained (e.g., "ت")
    pub type_var: String,
    /// The trait that the type must implement (e.g., "قابل_للعرض")
    pub trait_name: String,
}

/// Result of bound checking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundCheckResult {
    /// All bounds satisfied
    Satisfied,
    /// One or more bounds not satisfied, with error messages
    Unsatisfied(Vec<String>),
}

/// Check if a substitution satisfies a set of trait bounds.
///
/// I9.4.1: This function now uses a callback to verify trait bounds against
/// the actual trait registry (TraitImplRegistry / TraitChecker).
///
/// The callback `has_impl` should return true if the given type implements
/// the given trait (either as a standard built-in trait or a custom impl).
pub fn check_bounds<F>(
    substitution: &Substitution,
    bounds: &[TraitBound],
    has_impl: F,
) -> BoundCheckResult
where
    F: Fn(&str, &str) -> bool, // (type_name, trait_name) -> implements?
{
    let mut errors = Vec::new();
    
    for bound in bounds {
        if let Some(concrete_type) = substitution.get(&bound.type_var) {
            // Extract the concrete type name from PatternType
            let type_name = match concrete_type {
                PatternType::Concrete(name) => name.clone(),
                PatternType::TypeVariable(var) => var.clone(),
                PatternType::Generic { base, .. } => base.clone(),
                PatternType::Array { element, .. } => format!("مصفوفة<{}>", element),
            };
            
            // Check if the concrete type implements the required trait
            if !has_impl(&type_name, &bound.trait_name) {
                errors.push(format!(
                    "Type {} does not implement trait {}",
                    type_name, bound.trait_name
                ));
            }
        } else {
            errors.push(format!(
                "Type variable {} not found in substitution",
                bound.type_var
            ));
        }
    }
    
    if errors.is_empty() {
        BoundCheckResult::Satisfied
    } else {
        BoundCheckResult::Unsatisfied(errors)
    }
}

/// I9.3 Stage 4.4 — Type String Parser
///
/// Parses type strings (e.g., "قائمة<ت>", "مصفوفة<عدد>", "خريطة<نص, عدد>")
/// into PatternType structs for unification.
///
/// This is a simple parser that handles the common cases needed for generic impl matching.
pub fn parse_type_string(s: &str) -> Result<PatternType, String> {
    let s = s.trim();
    
    // Check for array syntax: مصفوفة<ت> or مصفوفة<ت, 32>
    if s.starts_with("مصفوفة<") {
        return parse_array_type(s);
    }
    
    // Check for generic syntax: قائمة<ت>, خريطة<مفتاح, قيمة>
    if let Some(lt_pos) = s.find('<') {
        if let Some(gt_pos) = s.rfind('>') {
            let base = &s[..lt_pos];
            let args_str = &s[lt_pos + 1..gt_pos];
            
            let args = parse_type_args(args_str)?;
            return Ok(PatternType::Generic {
                base: base.to_string(),
                args,
            });
        }
    }
    
    // Concrete type or type variable
    if is_type_variable(s) {
        Ok(PatternType::TypeVariable(s.to_string()))
    } else {
        Ok(PatternType::Concrete(s.to_string()))
    }
}

/// Parse array type syntax: مصفوفة<ت> or مصفوفة<ت, 32>
fn parse_array_type(s: &str) -> Result<PatternType, String> {
    if !s.starts_with("مصفوفة<") {
        return Err(format!("Expected array type starting with 'مصفوفة<', got: {}", s));
    }
    
    let content_start = "مصفوفة<".len();
    let content_end = s.rfind('>').ok_or("Missing '>' in array type")?;
    let content = &s[content_start..content_end];
    
    // Split by comma to separate element type and size
    let parts: Vec<&str> = content.split(',').map(|p| p.trim()).collect();
    
    let element = parse_type_string(parts.get(0).unwrap_or(&""))?;
    
    let size = if parts.len() > 1 {
        let size_str = parts[1];
        if is_type_variable(size_str) {
            Some(PatternSize::Variable(size_str.to_string()))
        } else {
            Some(size_str.parse::<u64>()
                .map(PatternSize::Literal)
                .map_err(|_| format!("Invalid array size: {}", size_str))?)
        }
    } else {
        None
    };
    
    Ok(PatternType::Array {
        element: Box::new(element),
        size,
    })
}

/// Parse type arguments: "ت" or "ت, ن" or "قائمة<ت>, عدد"
fn parse_type_args(s: &str) -> Result<Vec<PatternType>, String> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    
    let mut args = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    
    for ch in s.chars() {
        match ch {
            '<' => {
                depth += 1;
                current.push(ch);
            }
            '>' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                if !current.trim().is_empty() {
                    args.push(parse_type_string(&current)?);
                }
                current.clear();
            }
            _ => {
                current.push(ch);
            }
        }
    }
    
    if !current.trim().is_empty() {
        args.push(parse_type_string(&current)?);
    }
    
    Ok(args)
}

/// Check if a string looks like a type variable (single Arabic letter like ت, ن, م)
fn is_type_variable(s: &str) -> bool {
    // Common type variables in Arabic: ت, ن, م, ك, etc.
    matches!(s, "ت" | "ن" | "م" | "ك" | "ث" | "ح" | "ص" | "ق" | "ف" | "ع")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pattern_type_display() {
        assert_eq!(format!("{}", PatternType::Concrete("عدد".to_string())), "عدد");
        assert_eq!(format!("{}", PatternType::TypeVariable("ت".to_string())), "ت");
        
        let list_t = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        assert_eq!(format!("{}", list_t), "قائمة<ت>");
        
        let array_t = PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: None,
        };
        assert_eq!(format!("{}", array_t), "مصفوفة<ت>");
    }

    #[test]
    fn test_substitution_basic() {
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        assert_eq!(sub.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
        assert_eq!(sub.get("ن"), None);
        assert_eq!(sub.len(), 1);
        assert!(!sub.is_empty());
    }

    #[test]
    fn test_substitution_merge() {
        let mut sub1 = Substitution::new();
        sub1.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        let mut sub2 = Substitution::new();
        sub2.add("ن".to_string(), PatternType::Concrete("32".to_string()));
        
        sub1.merge(sub2).unwrap();
        assert_eq!(sub1.len(), 2);
    }

    #[test]
    fn test_substitution_merge_conflict() {
        let mut sub1 = Substitution::new();
        sub1.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        let mut sub2 = Substitution::new();
        sub2.add("ت".to_string(), PatternType::Concrete("نص".to_string()));
        
        assert!(sub1.merge(sub2).is_err());
    }

    // ═══════════════════════════════════════════════════════════════
    // Stage 4.2 — Unification Engine Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_unify_exact_match() {
        // ت = عدد
        let pattern = PatternType::TypeVariable("ت".to_string());
        let concrete = PatternType::Concrete("عدد".to_string());
        
        let result = unify(&pattern, &concrete).unwrap();
        assert_eq!(result.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
    }

    #[test]
    fn test_unify_nested_generics() {
        // قائمة<ت> = قائمة<عدد>
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        let concrete = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Concrete("عدد".to_string())],
        };
        
        let result = unify(&pattern, &concrete).unwrap();
        assert_eq!(result.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
    }

    #[test]
    fn test_unify_multiple_params() {
        // خريطة<مفتاح, قيمة> = خريطة<نص, عدد>
        let pattern = PatternType::Generic {
            base: "خريطة".to_string(),
            args: vec![
                PatternType::TypeVariable("مفتاح".to_string()),
                PatternType::TypeVariable("قيمة".to_string()),
            ],
        };
        let concrete = PatternType::Generic {
            base: "خريطة".to_string(),
            args: vec![
                PatternType::Concrete("نص".to_string()),
                PatternType::Concrete("عدد".to_string()),
            ],
        };
        
        let result = unify(&pattern, &concrete).unwrap();
        assert_eq!(result.get("مفتاح"), Some(&PatternType::Concrete("نص".to_string())));
        assert_eq!(result.get("قيمة"), Some(&PatternType::Concrete("عدد".to_string())));
    }

    #[test]
    fn test_unify_const_generics() {
        // مصفوفة<ت, ن> = مصفوفة<عدد, 32>
        let pattern = PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: Some(PatternSize::Variable("ن".to_string())),
        };
        let concrete = PatternType::Array {
            element: Box::new(PatternType::Concrete("عدد".to_string())),
            size: Some(PatternSize::Literal(32)),
        };
        
        let result = unify(&pattern, &concrete).unwrap();
        assert_eq!(result.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
        assert_eq!(result.get("ن"), Some(&PatternType::Concrete("32".to_string())));
    }

    #[test]
    fn test_unify_array_without_size() {
        // مصفوفة<ت> = مصفوفة<عدد>
        let pattern = PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: None,
        };
        let concrete = PatternType::Array {
            element: Box::new(PatternType::Concrete("عدد".to_string())),
            size: None,
        };
        
        let result = unify(&pattern, &concrete).unwrap();
        assert_eq!(result.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
    }

    #[test]
    fn test_unify_concrete_mismatch() {
        // عدد ≠ نص
        let pattern = PatternType::Concrete("عدد".to_string());
        let concrete = PatternType::Concrete("نص".to_string());
        
        assert!(unify(&pattern, &concrete).is_err());
    }

    #[test]
    fn test_unify_generic_base_mismatch() {
        // قائمة<ت> ≠ خريطة<عدد>
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        let concrete = PatternType::Generic {
            base: "خريطة".to_string(),
            args: vec![PatternType::Concrete("عدد".to_string())],
        };
        
        assert!(unify(&pattern, &concrete).is_err());
    }

    #[test]
    fn test_unify_arity_mismatch() {
        // قائمة<ت> ≠ قائمة<ت, ن>
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        let concrete = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![
                PatternType::TypeVariable("ت".to_string()),
                PatternType::TypeVariable("ن".to_string()),
            ],
        };
        
        assert!(unify(&pattern, &concrete).is_err());
    }

    #[test]
    fn test_unify_variable_consistency() {
        // ت = عدد, then ت = عدد again should succeed
        let pattern = PatternType::TypeVariable("ت".to_string());
        let concrete = PatternType::Concrete("عدد".to_string());
        
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        // Unifying again with the same binding should succeed
        unify_with_substitution(&pattern, &concrete, &mut sub).unwrap();
    }

    #[test]
    fn test_unify_variable_conflict() {
        // ت = عدد, then ت = نص should fail
        let pattern = PatternType::TypeVariable("ت".to_string());
        let concrete = PatternType::Concrete("نص".to_string());
        
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        assert!(unify_with_substitution(&pattern, &concrete, &mut sub).is_err());
    }

    // ═══════════════════════════════════════════════════════════════
    // Stage 4.3 — Bound Checking Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_check_bounds_satisfied() {
        // ت: قابل_للعرض, with substitution ت = عدد
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        let bounds = vec![TraitBound {
            type_var: "ت".to_string(),
            trait_name: "قابل_للعرض".to_string(),
        }];
        
        // Callback that always returns true (for testing)
        let result = check_bounds(&sub, &bounds, |_, _| true);
        assert_eq!(result, BoundCheckResult::Satisfied);
    }

    #[test]
    fn test_check_bounds_missing_variable() {
        // ت: قابل_للعرض, but substitution doesn't contain ت
        let sub = Substitution::new();
        
        let bounds = vec![TraitBound {
            type_var: "ت".to_string(),
            trait_name: "قابل_للعرض".to_string(),
        }];
        
        let result = check_bounds(&sub, &bounds, |_, _| true);
        assert!(matches!(result, BoundCheckResult::Unsatisfied(_)));
    }

    #[test]
    fn test_check_bounds_multiple() {
        // ت: قابل_للعرض + قابل_للطباعة
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        let bounds = vec![
            TraitBound {
                type_var: "ت".to_string(),
                trait_name: "قابل_للعرض".to_string(),
            },
            TraitBound {
                type_var: "ت".to_string(),
                trait_name: "قابل_للطباعة".to_string(),
            },
        ];
        
        // Callback that always returns true (for testing)
        let result = check_bounds(&sub, &bounds, |_, _| true);
        assert_eq!(result, BoundCheckResult::Satisfied);
    }

    #[test]
    fn test_check_bounds_rejected() {
        // ت: قابل_للعرض, with substitution ت = عدد
        // But callback returns false (trait not implemented)
        let mut sub = Substitution::new();
        sub.add("ت".to_string(), PatternType::Concrete("عدد".to_string()));
        
        let bounds = vec![TraitBound {
            type_var: "ت".to_string(),
            trait_name: "قابل_للعرض".to_string(),
        }];
        
        // Callback that returns false (trait not implemented)
        let result = check_bounds(&sub, &bounds, |_, _| false);
        assert!(matches!(result, BoundCheckResult::Unsatisfied(_)));
    }

    // ═══════════════════════════════════════════════════════════════
    // Stage 4.4 — Type String Parser Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_parse_concrete_type() {
        let result = parse_type_string("عدد").unwrap();
        assert_eq!(result, PatternType::Concrete("عدد".to_string()));
    }

    #[test]
    fn test_parse_type_variable() {
        let result = parse_type_string("ت").unwrap();
        assert_eq!(result, PatternType::TypeVariable("ت".to_string()));
    }

    #[test]
    fn test_parse_generic_single_arg() {
        let result = parse_type_string("قائمة<ت>").unwrap();
        assert_eq!(result, PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        });
    }

    #[test]
    fn test_parse_generic_concrete_arg() {
        let result = parse_type_string("قائمة<عدد>").unwrap();
        assert_eq!(result, PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Concrete("عدد".to_string())],
        });
    }

    #[test]
    fn test_parse_generic_multiple_args() {
        let result = parse_type_string("خريطة<م, ق>").unwrap();
        assert_eq!(result, PatternType::Generic {
            base: "خريطة".to_string(),
            args: vec![
                PatternType::TypeVariable("م".to_string()),
                PatternType::TypeVariable("ق".to_string()),
            ],
        });
    }

    #[test]
    fn test_parse_array_without_size() {
        let result = parse_type_string("مصفوفة<ت>").unwrap();
        assert_eq!(result, PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: None,
        });
    }

    #[test]
    fn test_parse_array_with_literal_size() {
        let result = parse_type_string("مصفوفة<ت, 32>").unwrap();
        assert_eq!(result, PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: Some(PatternSize::Literal(32)),
        });
    }

    #[test]
    fn test_parse_array_with_variable_size() {
        let result = parse_type_string("مصفوفة<ت, ن>").unwrap();
        assert_eq!(result, PatternType::Array {
            element: Box::new(PatternType::TypeVariable("ت".to_string())),
            size: Some(PatternSize::Variable("ن".to_string())),
        });
    }

    #[test]
    fn test_parse_nested_generic() {
        let result = parse_type_string("قائمة<مصفوفة<ت>>").unwrap();
        assert_eq!(result, PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Array {
                element: Box::new(PatternType::TypeVariable("ت".to_string())),
                size: None,
            }],
        });
    }

    // ═══════════════════════════════════════════════════════════════
    // I9.3 Stage 4 — Architectural Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_generic_matching_permutation_invariance() {
        // D8 extended: Generic matching must be independent of candidate order
        // Same unification operation produces consistent results
        
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        let concrete = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Concrete("عدد".to_string())],
        };
        
        // Unification should produce consistent results when called multiple times
        let result1 = unify(&pattern, &concrete).unwrap();
        let result2 = unify(&pattern, &concrete).unwrap();
        
        // Results should be identical
        assert_eq!(result1.get("ت"), result2.get("ت"));
        assert_eq!(result1.len(), result2.len());
    }

    #[test]
    fn test_substitution_correctness() {
        // Verify substitution correctness for monomorphization
        // impl<T> Trait for List<T> with List<Number> should give T = Number
        
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::TypeVariable("ت".to_string())],
        };
        let concrete = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Concrete("عدد".to_string())],
        };
        
        let substitution = unify(&pattern, &concrete).unwrap();
        
        // Verify the substitution maps T to Number
        assert_eq!(substitution.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
        
        // This substitution can be used later for monomorphization:
        // - Replace T with Number in the impl method body
        // - Generate specialized MIR for List<Number>#method
    }

    #[test]
    fn test_substitution_nested_correctness() {
        // Verify substitution for nested generics
        // impl<T> Trait for List<Array<T>> with List<Array<Number>> should give T = Number
        
        let pattern = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Array {
                element: Box::new(PatternType::TypeVariable("ت".to_string())),
                size: None,
            }],
        };
        let concrete = PatternType::Generic {
            base: "قائمة".to_string(),
            args: vec![PatternType::Array {
                element: Box::new(PatternType::Concrete("عدد".to_string())),
                size: None,
            }],
        };
        
        let substitution = unify(&pattern, &concrete).unwrap();
        
        // Verify the substitution maps T to Number
        assert_eq!(substitution.get("ت"), Some(&PatternType::Concrete("عدد".to_string())));
    }
}
