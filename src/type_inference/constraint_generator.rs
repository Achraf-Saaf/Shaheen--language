// ═══════════════════════════════════════════════════════════════════════
// C2.1 — Constraint Generator with canonical TypeTerm.
//
// Generates TypeConstraints with TypeTerm (not strings). The generator
// allocates fresh inference variables and emits equality/trait constraints
// that the solver resolves via TypeTerm unification.
// ═══════════════════════════════════════════════════════════════════════

use crate::semantic::ShahinType;
use crate::type_inference::error::{
    CompoundType, ConstraintOrigin, PrimitiveType, TypeConstraint, TypeError, TypeTerm, TypeVarKind,
};
use std::collections::HashMap;

/// Constraint generator — allocates fresh type variables and emits constraints.
pub struct ConstraintGenerator {
    next_type_var: usize,
    constraints: Vec<TypeConstraint>,
    #[allow(dead_code)]
    type_var_map: HashMap<usize, ShahinType>,
}

impl ConstraintGenerator {
    /// Create a new constraint generator.
    pub fn new() -> Self {
        Self {
            next_type_var: 0,
            constraints: Vec::new(),
            type_var_map: HashMap::new(),
        }
    }

    /// Allocate a fresh inference variable.
    pub fn fresh_type_var(&mut self) -> TypeVarKind {
        let id = self.next_type_var;
        self.next_type_var += 1;
        TypeVarKind::InferenceVar(id)
    }

    /// Allocate a fresh generic parameter variable.
    pub fn fresh_generic_param(&mut self) -> TypeVarKind {
        let id = self.next_type_var;
        self.next_type_var += 1;
        TypeVarKind::GenericParam(id)
    }

    /// Add a constraint.
    pub fn add_constraint(&mut self, constraint: TypeConstraint) {
        self.constraints.push(constraint);
    }

    /// Get all constraints.
    pub fn get_constraints(&self) -> &[TypeConstraint] {
        &self.constraints
    }

    /// Get constraint count.
    pub fn constraint_count(&self) -> usize {
        self.constraints.len()
    }

    /// Get the next type var ID (for testing).
    pub fn next_type_var_id(&self) -> usize {
        self.next_type_var
    }

    /// Emit: var = concrete_type
    pub fn emit_equality(&mut self, var: TypeVarKind, ty: TypeTerm, origin: ConstraintOrigin) {
        self.add_constraint(TypeConstraint::Equality {
            lhs: var,
            rhs: ty,
            origin,
        });
    }

    /// Emit: var: trait_name
    pub fn emit_trait_bound(&mut self, var: TypeVarKind, trait_name: String) {
        self.add_constraint(TypeConstraint::Trait {
            type_var: var,
            trait_name,
            origin: ConstraintOrigin::TraitBound,
        });
    }

    /// Generate constraints for a literal expression.
    pub fn generate_literal(&mut self, literal: &str) -> Result<ShahinType, TypeError> {
        if let Ok(_) = literal.parse::<i64>() {
            Ok(ShahinType::Number)
        } else if let Ok(_) = literal.parse::<f64>() {
            Ok(ShahinType::Float)
        } else if literal.starts_with('"') || literal.starts_with("'") {
            Ok(ShahinType::Str)
        } else if literal == "صحيح" || literal == "خطأ" {
            Ok(ShahinType::Boolean)
        } else {
            Err(TypeError::CannotInfer(format!(
                "Unknown literal: {}",
                literal
            )))
        }
    }

    /// Generate constraints for a binary operation.
    pub fn generate_binary_op(
        &mut self,
        left: &ShahinType,
        right: &ShahinType,
        op: &str,
    ) -> Result<ShahinType, TypeError> {
        if ["+", "-", "*", "/"].contains(&op) {
            if let ShahinType::TypeVar(id) = left {
                self.emit_equality(
                    TypeVarKind::InferenceVar(*id),
                    TypeTerm::Primitive(PrimitiveType::Number),
                    ConstraintOrigin::BinaryOp,
                );
            }
            if let ShahinType::TypeVar(id) = right {
                self.emit_equality(
                    TypeVarKind::InferenceVar(*id),
                    TypeTerm::Primitive(PrimitiveType::Number),
                    ConstraintOrigin::BinaryOp,
                );
            }
            Ok(ShahinType::Number)
        } else {
            let result_var = self.fresh_type_var();
            Ok(ShahinType::TypeVar(match result_var {
                TypeVarKind::InferenceVar(id) => id,
                _ => {
                    return Err(TypeError::InferenceFailed(
                        "Invalid type variable kind".to_string(),
                    ))
                }
            }))
        }
    }

    /// Generate constraints for a let binding.
    pub fn generate_let_binding(
        &mut self,
        expr_type: &ShahinType,
    ) -> Result<ShahinType, TypeError> {
        if let ShahinType::TypeVar(id) = expr_type {
            let var = TypeVarKind::InferenceVar(*id);
            self.emit_equality(
                var,
                shahin_type_to_term(expr_type),
                ConstraintOrigin::LetBinding,
            );
            Ok(expr_type.clone())
        } else {
            Ok(expr_type.clone())
        }
    }

    /// Generate constraints for a function call.
    pub fn generate_function_call(
        &mut self,
        _func_type: &ShahinType,
        _arg_types: &[ShahinType],
    ) -> Result<ShahinType, TypeError> {
        let result_var = self.fresh_type_var();
        Ok(ShahinType::TypeVar(match result_var {
            TypeVarKind::InferenceVar(id) => id,
            _ => {
                return Err(TypeError::InferenceFailed(
                    "Invalid type variable kind".to_string(),
                ))
            }
        }))
    }

    /// Generate a generic parameter.
    pub fn generate_generic_param(&mut self, param_id: usize) -> TypeVarKind {
        TypeVarKind::GenericParam(param_id)
    }

    /// Generate a trait constraint.
    pub fn generate_trait_constraint(&mut self, type_var: TypeVarKind, trait_name: String) {
        self.emit_trait_bound(type_var, trait_name);
    }

    /// Reset the generator.
    pub fn reset(&mut self) {
        self.next_type_var = 0;
        self.constraints.clear();
        self.type_var_map.clear();
    }
}

impl Default for ConstraintGenerator {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert primitive source aliases that arrive through the generic AST variant
/// into the same canonical primitive terms used by literal inference.
pub(crate) fn primitive_alias_to_term(name: &str) -> Option<TypeTerm> {
    let primitive = match name {
        "عدد" | "رقم" | "int" | "Number" => PrimitiveType::Number,
        "عدد32" | "int32" | "i32" | "Int32" => PrimitiveType::Int32,
        "عدد64" | "int64" | "i64" | "Int64" => PrimitiveType::Int64,
        "عشري" | "عائم" | "float" | "Float" => PrimitiveType::Float,
        "عشري32" | "float32" | "f32" | "Float32" => PrimitiveType::Float32,
        "عشري64" | "float64" | "f64" | "Float64" => PrimitiveType::Float64,
        "منطقي" | "بوليان" | "منطق" | "bool" | "Bool" | "Boolean" => {
            PrimitiveType::Boolean
        }
        "حرف" | "char" | "Character" | "Char" => PrimitiveType::Char,
        "بايت" | "byte" | "u8" | "Byte" => PrimitiveType::Byte,
        "نص" | "string" | "Str" | "String" => PrimitiveType::Str,
        "فارغ" | "فراغ" | "void" | "Void" | "()" => PrimitiveType::Void,
        _ => return None,
    };
    Some(TypeTerm::Primitive(primitive))
}

/// Convert a ShahinType to a TypeTerm — the canonical bridge between
/// System A (semantic) and System B (type inference).
pub fn shahin_type_to_term(ty: &ShahinType) -> TypeTerm {
    match ty {
        ShahinType::Number => TypeTerm::Primitive(PrimitiveType::Number),
        ShahinType::Float => TypeTerm::Primitive(PrimitiveType::Float),
        ShahinType::Int32 => TypeTerm::Primitive(PrimitiveType::Int32),
        ShahinType::Int64 => TypeTerm::Primitive(PrimitiveType::Int64),
        ShahinType::Float32 => TypeTerm::Primitive(PrimitiveType::Float32),
        ShahinType::Float64 => TypeTerm::Primitive(PrimitiveType::Float64),
        ShahinType::Boolean => TypeTerm::Primitive(PrimitiveType::Boolean),
        ShahinType::Char => TypeTerm::Primitive(PrimitiveType::Char),
        ShahinType::Byte => TypeTerm::Primitive(PrimitiveType::Byte),
        ShahinType::Str => TypeTerm::Primitive(PrimitiveType::Str),
        ShahinType::Void => TypeTerm::Primitive(PrimitiveType::Void),
        ShahinType::TypeVar(id) => TypeTerm::Var(TypeVarKind::InferenceVar(*id)),
        ShahinType::Function(params, ret) => TypeTerm::Compound(CompoundType::Function {
            params: params.iter().map(shahin_type_to_term).collect(),
            ret: Box::new(shahin_type_to_term(ret)),
        }),
        ShahinType::UnsafeFunction(params, ret) => {
            TypeTerm::Compound(CompoundType::UnsafeFunction {
                params: params.iter().map(shahin_type_to_term).collect(),
                ret: Box::new(shahin_type_to_term(ret)),
            })
        }
        ShahinType::Array(inner, len) => TypeTerm::Compound(CompoundType::Array {
            element: Box::new(shahin_type_to_term(inner)),
            len: len.as_ref().and_then(|ce| match ce {
                crate::const_eval::ConstExpr::Literal(crate::const_eval::ConstValue::Int(n)) => {
                    Some(*n as usize)
                }
                _ => None,
            }),
        }),
        ShahinType::Ref(inner, mutable) => TypeTerm::Compound(CompoundType::Reference {
            inner: Box::new(shahin_type_to_term(inner)),
            mutable: *mutable,
        }),
        ShahinType::Optional(inner) => {
            TypeTerm::Compound(CompoundType::Optional(Box::new(shahin_type_to_term(inner))))
        }
        ShahinType::Pointer(inner) => {
            TypeTerm::Compound(CompoundType::Pointer(Box::new(shahin_type_to_term(inner))))
        }
        ShahinType::Generic(name, args) => {
            if args.is_empty() {
                if let Some(primitive) = primitive_alias_to_term(name) {
                    primitive
                } else {
                    TypeTerm::Compound(CompoundType::Named {
                        name: name.clone(),
                        args: Vec::new(),
                    })
                }
            } else {
                TypeTerm::Compound(CompoundType::Named {
                    name: name.clone(),
                    args: args.iter().map(shahin_type_to_term).collect(),
                })
            }
        }
        ShahinType::Struct(name, fields) => TypeTerm::Compound(CompoundType::NamedStruct {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(n, t)| (n.clone(), shahin_type_to_term(t)))
                .collect(),
        }),
        ShahinType::Enum(name, variants) => TypeTerm::Compound(CompoundType::NamedEnum {
            name: name.clone(),
            variants: variants
                .iter()
                .map(|v| {
                    (
                        v.name.clone(),
                        v.fields
                            .iter()
                            .map(|(_, t)| shahin_type_to_term(t))
                            .collect(),
                    )
                })
                .collect(),
        }),
        ShahinType::TraitObject(name) => {
            TypeTerm::Compound(CompoundType::TraitObject(name.clone()))
        }
        ShahinType::Future(inner) => {
            TypeTerm::Compound(CompoundType::Future(Box::new(shahin_type_to_term(inner))))
        }
        ShahinType::EnumVariant(enum_name, variant_name) => {
            TypeTerm::Compound(CompoundType::EnumVariant {
                enum_name: enum_name.clone(),
                variant_name: variant_name.clone(),
            })
        }
        ShahinType::Send => TypeTerm::Marker("Send".to_string()),
        ShahinType::Sync => TypeTerm::Marker("Sync".to_string()),
        ShahinType::Region(inner) => {
            TypeTerm::Compound(CompoundType::Region(Box::new(shahin_type_to_term(inner))))
        }
        ShahinType::Unknown => TypeTerm::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fresh_type_var() {
        let mut gen = ConstraintGenerator::new();
        let var1 = gen.fresh_type_var();
        let var2 = gen.fresh_type_var();

        assert_ne!(var1, var2);
        assert_eq!(gen.next_type_var, 2);
    }

    #[test]
    fn test_generate_literal_number() {
        let mut gen = ConstraintGenerator::new();
        let result = gen.generate_literal("42");
        assert_eq!(result, Ok(ShahinType::Number));
    }

    #[test]
    fn test_generate_literal_string() {
        let mut gen = ConstraintGenerator::new();
        let result = gen.generate_literal("\"hello\"");
        assert_eq!(result, Ok(ShahinType::Str));
    }

    #[test]
    fn test_generate_binary_op() {
        let mut gen = ConstraintGenerator::new();
        let left = ShahinType::TypeVar(0);
        let right = ShahinType::TypeVar(1);

        let result = gen.generate_binary_op(&left, &right, "+");

        assert_eq!(result, Ok(ShahinType::Number));
        assert_eq!(gen.constraint_count(), 2);
    }

    #[test]
    fn test_emit_equality() {
        let mut gen = ConstraintGenerator::new();
        gen.emit_equality(
            TypeVarKind::InferenceVar(0),
            TypeTerm::Primitive(PrimitiveType::Number),
            ConstraintOrigin::Assignment,
        );
        assert_eq!(gen.constraint_count(), 1);
    }

    #[test]
    fn test_reset() {
        let mut gen = ConstraintGenerator::new();
        gen.fresh_type_var();
        gen.emit_equality(
            TypeVarKind::InferenceVar(0),
            TypeTerm::Primitive(PrimitiveType::Number),
            ConstraintOrigin::Assignment,
        );

        gen.reset();

        assert_eq!(gen.next_type_var, 0);
        assert_eq!(gen.constraint_count(), 0);
    }

    #[test]
    fn test_shahin_type_to_term() {
        assert_eq!(
            shahin_type_to_term(&ShahinType::Number),
            TypeTerm::Primitive(PrimitiveType::Number)
        );
        assert_eq!(
            shahin_type_to_term(&ShahinType::Str),
            TypeTerm::Primitive(PrimitiveType::Str)
        );
        assert_eq!(
            shahin_type_to_term(&ShahinType::TypeVar(42)),
            TypeTerm::Var(TypeVarKind::InferenceVar(42))
        );
    }

    #[test]
    fn test_arabic_and_canonical_primitive_aliases_bridge_to_primitives() {
        let cases = [
            ("عدد", PrimitiveType::Number),
            ("رقم", PrimitiveType::Number),
            ("عدد32", PrimitiveType::Int32),
            ("عدد64", PrimitiveType::Int64),
            ("عشري", PrimitiveType::Float),
            ("عائم", PrimitiveType::Float),
            ("عشري32", PrimitiveType::Float32),
            ("عشري64", PrimitiveType::Float64),
            ("منطقي", PrimitiveType::Boolean),
            ("بوليان", PrimitiveType::Boolean),
            ("منطق", PrimitiveType::Boolean),
            ("حرف", PrimitiveType::Char),
            ("بايت", PrimitiveType::Byte),
            ("نص", PrimitiveType::Str),
            ("فارغ", PrimitiveType::Void),
            ("فراغ", PrimitiveType::Void),
            ("Number", PrimitiveType::Number),
            ("Int32", PrimitiveType::Int32),
            ("Int64", PrimitiveType::Int64),
            ("Float32", PrimitiveType::Float32),
            ("Float64", PrimitiveType::Float64),
            ("Boolean", PrimitiveType::Boolean),
            ("String", PrimitiveType::Str),
            ("Void", PrimitiveType::Void),
        ];

        for (name, expected) in cases {
            let ty = ShahinType::Generic(name.to_string(), Vec::new());
            assert_eq!(
                shahin_type_to_term(&ty),
                TypeTerm::Primitive(expected),
                "primitive alias {name:?} must map to its canonical primitive term"
            );
        }
    }

    #[test]
    fn test_unknown_zero_arg_generic_stays_named() {
        let ty = ShahinType::Generic("Point".to_string(), Vec::new());
        assert_eq!(
            shahin_type_to_term(&ty),
            TypeTerm::Compound(CompoundType::Named {
                name: "Point".to_string(),
                args: Vec::new(),
            })
        );
    }
}
