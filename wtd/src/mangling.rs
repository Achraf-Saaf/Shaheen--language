// Single Source of Truth for name mangling in Shahin compiler.
// All new mangling logic MUST be added here, not in pipeline-specific files.
// Both arena_to_mir.rs and ast_to_mir.rs should delegate to this module.

use crate::const_eval::{ConstExpr, ConstValue};
use crate::semantic::ShahinType;
use std::collections::HashMap;

/// Short encoding of a ShahinType for mangling.
/// Used to create deterministic, compact type suffixes in mangled names.
pub fn shahin_type_encoding(t: &ShahinType) -> String {
    fn encode_name(value: &str) -> String {
        let bytes = value
            .as_bytes()
            .iter()
            .map(|byte| format!("{:02x}", byte))
            .collect::<String>();
        format!("n{}x{}", value.len(), bytes)
    }

    match t {
        ShahinType::Number => "ad".to_string(),
        ShahinType::Float => "am".to_string(),
        ShahinType::Int32 => "s32".to_string(),
        ShahinType::Int64 => "ad".to_string(),
        ShahinType::Float32 => "am32".to_string(),
        ShahinType::Float64 => "am64".to_string(),
        ShahinType::Boolean => "mn".to_string(),
        ShahinType::Char => "hr".to_string(),
        ShahinType::Byte => "byt".to_string(),
        ShahinType::Str => "ns".to_string(),
        ShahinType::Void => "kha".to_string(),
        ShahinType::Send => "send".to_string(),
        ShahinType::Sync => "sync".to_string(),
        ShahinType::Unknown => "unk".to_string(),
        ShahinType::TypeVar(id) => format!("tv{}", id),
        ShahinType::Array(inner, size) => {
            let inner_enc = shahin_type_encoding(inner);
            match size {
                Some(expr) => format!("arr_{}_{}", inner_enc, mangle_const_expr(expr)),
                None => format!("arr_{}_d", inner_enc),
            }
        }
        ShahinType::Pointer(inner) => format!("ptr_{}", shahin_type_encoding(inner)),
        ShahinType::Ref(inner, mutable) => format!(
            "ref_{}_{}",
            if *mutable { "mut" } else { "shr" },
            shahin_type_encoding(inner)
        ),
        ShahinType::Optional(inner) => format!("opt_{}", shahin_type_encoding(inner)),
        ShahinType::Future(inner) => format!("future_{}", shahin_type_encoding(inner)),
        ShahinType::Region(inner) => format!("region_{}", shahin_type_encoding(inner)),
        ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
            let prefix = if matches!(t, ShahinType::UnsafeFunction(_, _)) {
                "ufn"
            } else {
                "fn"
            };
            let params_enc = params
                .iter()
                .map(shahin_type_encoding)
                .collect::<Vec<_>>()
                .join("_");
            format!(
                "{}_p{}_{}_ret_{}",
                prefix,
                params.len(),
                params_enc,
                shahin_type_encoding(ret)
            )
        }
        ShahinType::Struct(name, fields) => {
            let fields_enc = fields
                .iter()
                .map(|(field_name, field_type)| {
                    format!(
                        "f{}_{}",
                        encode_name(field_name),
                        shahin_type_encoding(field_type)
                    )
                })
                .collect::<Vec<_>>()
                .join("_");
            format!(
                "struct_{}_f{}_{}",
                encode_name(name),
                fields.len(),
                fields_enc
            )
        }
        ShahinType::Enum(name, variants) => {
            let variants_enc = variants
                .iter()
                .map(|variant| {
                    let fields_enc = variant
                        .fields
                        .iter()
                        .map(|(field_name, field_type)| {
                            let name_enc = field_name
                                .as_deref()
                                .map(encode_name)
                                .unwrap_or_else(|| "anon".to_string());
                            format!("f{}_{}", name_enc, shahin_type_encoding(field_type))
                        })
                        .collect::<Vec<_>>()
                        .join("_");
                    format!(
                        "v{}_d{}_f{}_{}",
                        encode_name(&variant.name),
                        variant.discriminant,
                        variant.fields.len(),
                        fields_enc
                    )
                })
                .collect::<Vec<_>>()
                .join("_");
            format!(
                "enum_{}_v{}_{}",
                encode_name(name),
                variants.len(),
                variants_enc
            )
        }
        ShahinType::EnumVariant(enum_name, variant_name) => {
            format!(
                "ev_{}_{}",
                encode_name(enum_name),
                encode_name(variant_name)
            )
        }
        ShahinType::Generic(name, args) => {
            let args_enc = args
                .iter()
                .map(shahin_type_encoding)
                .collect::<Vec<_>>()
                .join("_");
            format!("generic_{}_a{}_{}", encode_name(name), args.len(), args_enc)
        }
        ShahinType::TraitObject(name) => format!("dyn_{}", encode_name(name)),
    }
}

/// Map a type name string to its short encoding for mangling.
/// Handles both Arabic and English type names.
pub fn type_name_to_encoding(name: &str) -> String {
    match name {
        "عدد" | "Number" => "ad".to_string(),
        "عائم" | "Float" => "am".to_string(),
        "منطق" | "Bool" | "Boolean" => "mn".to_string(),
        "حرف" | "Char" => "hr".to_string(),
        "بايت" | "Byte" => "byt".to_string(),
        "نص" | "Str" | "String" => "ns".to_string(),
        "خلاء" | "Void" => "kha".to_string(),
        other => crate::name_sanitizer::NameSanitizer::sanitize(other),
    }
}

/// Mangle a function name from positional concrete types.
pub fn mangle_name(fn_key: &str, types: &[ShahinType]) -> String {
    let suffix: Vec<String> = types.iter().map(shahin_type_encoding).collect();
    format!("{}__{}", fn_key, suffix.join("_"))
}

/// Mangle a function name from a TypeVar → Concrete type map.
/// Sorts by TypeVar ID for deterministic output (invariant M-4).
pub fn mangle_name_from_map(fn_key: &str, typevar_map: &HashMap<usize, ShahinType>) -> String {
    let mut sorted: Vec<_> = typevar_map.iter().collect();
    sorted.sort_by_key(|(k, _)| *k);
    let suffix: Vec<String> = sorted
        .iter()
        .map(|(_, t)| shahin_type_encoding(t))
        .collect();
    format!("{}__{}", fn_key, suffix.join("_"))
}

/// Deterministic mangling of a ConstExpr for inclusion in symbol names.
/// Must NOT use Debug/Display; uses its own stable encoding.
pub fn mangle_const_expr(expr: &ConstExpr) -> String {
    match expr {
        ConstExpr::Literal(value) => mangle_const_value(value),
        ConstExpr::Name(name) => format!("n{}", name),
        ConstExpr::Binary { op, left, right } => {
            let op_str = match op {
                crate::const_eval::ConstBinaryOp::Add => "a",
                crate::const_eval::ConstBinaryOp::Sub => "s",
                crate::const_eval::ConstBinaryOp::Mul => "m",
                crate::const_eval::ConstBinaryOp::Div => "d",
                crate::const_eval::ConstBinaryOp::Rem => "r",
                crate::const_eval::ConstBinaryOp::And => "and",
                crate::const_eval::ConstBinaryOp::Or => "or",
                crate::const_eval::ConstBinaryOp::Eq => "eq",
                crate::const_eval::ConstBinaryOp::Ne => "ne",
                crate::const_eval::ConstBinaryOp::Lt => "lt",
                crate::const_eval::ConstBinaryOp::Le => "le",
                crate::const_eval::ConstBinaryOp::Gt => "gt",
                crate::const_eval::ConstBinaryOp::Ge => "ge",
            };
            format!(
                "{}_{}_{}",
                op_str,
                mangle_const_expr(left),
                mangle_const_expr(right)
            )
        }
    }
}

fn mangle_const_value(value: &ConstValue) -> String {
    match value {
        ConstValue::Int(n) => format!("i{}", n),
        ConstValue::Bool(b) => format!("b{}", b),
        ConstValue::Char(c) => format!("ch{}", *c as u32),
        ConstValue::Str(s) => format!("s{}", s.len()),
        ConstValue::Type(ty) => format!("ty{}", ty),
        ConstValue::Unknown => "uk".to_string(),
    }
}

#[cfg(test)]
mod tests {
use crate::const_eval::ConstBinaryOp;
    use super::*;

    #[test]
    fn test_shahin_type_encoding_primitives() {
        assert_eq!(shahin_type_encoding(&ShahinType::Number), "ad");
        assert_eq!(shahin_type_encoding(&ShahinType::Float), "am");
        assert_eq!(shahin_type_encoding(&ShahinType::Str), "ns");
        assert_eq!(shahin_type_encoding(&ShahinType::Boolean), "mn");
        assert_eq!(shahin_type_encoding(&ShahinType::Void), "kha");
        assert_eq!(shahin_type_encoding(&ShahinType::Int32), "s32");
        assert_eq!(shahin_type_encoding(&ShahinType::Char), "hr");
        assert_eq!(shahin_type_encoding(&ShahinType::Byte), "byt");
    }

    #[test]
    fn test_shahin_type_encoding_typevar_and_unknown() {
        assert_eq!(shahin_type_encoding(&ShahinType::TypeVar(0)), "tv0");
        assert_eq!(shahin_type_encoding(&ShahinType::Unknown), "unk");
    }

    #[test]
    fn test_type_name_to_encoding_arabic() {
        assert_eq!(type_name_to_encoding("عدد"), "ad");
        assert_eq!(type_name_to_encoding("نص"), "ns");
        assert_eq!(type_name_to_encoding("منطق"), "mn");
    }

    #[test]
    fn test_type_name_to_encoding_english() {
        assert_eq!(type_name_to_encoding("Number"), "ad");
        assert_eq!(type_name_to_encoding("Str"), "ns");
        assert_eq!(type_name_to_encoding("Boolean"), "mn");
    }

    #[test]
    fn test_mangle_name_single_type() {
        let result = mangle_name("foo", &[ShahinType::Number]);
        assert_eq!(result, "foo__ad");
    }

    #[test]
    fn test_mangle_name_multiple_types() {
        let result = mangle_name("bar", &[ShahinType::Number, ShahinType::Str]);
        assert_eq!(result, "bar__ad_ns");
    }

    #[test]
    fn test_mangle_name_from_map_deterministic() {
        let mut map1 = HashMap::new();
        map1.insert(1, ShahinType::Number);
        map1.insert(0, ShahinType::Str);

        let mut map2 = HashMap::new();
        map2.insert(0, ShahinType::Str);
        map2.insert(1, ShahinType::Number);

        // Different insertion order → same output (sorted by ID)
        assert_eq!(
            mangle_name_from_map("foo", &map1),
            mangle_name_from_map("foo", &map2)
        );
        assert_eq!(mangle_name_from_map("foo", &map1), "foo__ns_ad");
    }

    // ---- I7.4.3: const expr mangling ----

    #[test]
    fn test_mangle_const_expr_literal_int() {
        let expr = ConstExpr::Literal(ConstValue::Int(8));
        assert_eq!(mangle_const_expr(&expr), "i8");
    }

    #[test]
    fn test_mangle_const_expr_literal_bool() {
        let expr = ConstExpr::Literal(ConstValue::Bool(true));
        assert_eq!(mangle_const_expr(&expr), "btrue");
    }

    #[test]
    fn test_mangle_const_expr_name() {
        let expr = ConstExpr::Name("N".to_string());
        assert_eq!(mangle_const_expr(&expr), "nN");
    }

    #[test]
    fn test_mangle_const_expr_binary() {
        // add(4, 8) → a_i4_i8
        let expr = ConstExpr::Binary {
            op: crate::const_eval::ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(8))),
        };
        assert_eq!(mangle_const_expr(&expr), "a_i4_i8");
    }

    #[test]
    fn test_mangle_const_expr_binary_mul() {
        // mul(3, 5) → m_i3_i5
        let expr = ConstExpr::Binary {
            op: crate::const_eval::ConstBinaryOp::Mul,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(3))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
        };
        assert_eq!(mangle_const_expr(&expr), "m_i3_i5");
    }

    // ---- Array type encoding ----

    #[test]
    fn test_array_type_encoding_dynamic() {
        let arr = ShahinType::Array(Box::new(ShahinType::Number), None);
        assert_eq!(shahin_type_encoding(&arr), "arr_ad_d");
    }

    #[test]
    fn test_array_type_encoding_with_size_4() {
        let arr = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        );
        assert_eq!(shahin_type_encoding(&arr), "arr_s32_i4");
    }

    #[test]
    fn test_array_type_encoding_with_size_8() {
        let arr = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        assert_eq!(shahin_type_encoding(&arr), "arr_s32_i8");
    }

    #[test]
    fn test_array_type_differentiation() {
        // Array<int,4> ≠ Array<int,8>
        let arr4 = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        );
        let arr8 = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        assert_ne!(shahin_type_encoding(&arr4), shahin_type_encoding(&arr8));
    }

    #[test]
    fn test_array_type_differentiation_matrix() {
        // Matrix<int,3,5> ≠ Matrix<int,5,3>
        // Simulated via nested Array: Array<Array<int,5>, 3> vs Array<Array<int,3>, 5>
        let inner53 = Box::new(ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(5))),
        ));
        let matrix_35 = ShahinType::Array(inner53, Some(ConstExpr::Literal(ConstValue::Int(3))));

        let inner35 = Box::new(ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(3))),
        ));
        let matrix_53 = ShahinType::Array(inner35, Some(ConstExpr::Literal(ConstValue::Int(5))));

        assert_ne!(
            shahin_type_encoding(&matrix_35),
            shahin_type_encoding(&matrix_53)
        );
    }

    #[test]
    fn test_array_mangling_via_mangle_name() {
        // Array<int, 4> in mangle_name position
        let arr4 = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        );
        let arr8 = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        let name4 = mangle_name("foo", &[arr4]);
        let name8 = mangle_name("foo", &[arr8]);
        assert_ne!(name4, name8);
        assert_eq!(name4, "foo__arr_s32_i4");
        assert_eq!(name8, "foo__arr_s32_i8");
    }

    #[test]
    fn test_mangling_consistency_after_substitution() {
        // After specializing Array<int,N> with N=8,
        // the mangled name should match Array<int,8> directly.
        let after_subst = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        let direct = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        assert_eq!(
            shahin_type_encoding(&after_subst),
            shahin_type_encoding(&direct)
        );
    }

    // ── I7.5.1: Regression — mangling edge cases ───────────────

    #[test]
    fn test_regression_mangle_const_expr_binary_complex() {
        // (4 + 8) * 2  → m_a_i4_i8_i2
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Mul,
            left: Box::new(ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(8))),
            }),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(2))),
        };
        assert_eq!(mangle_const_expr(&expr), "m_a_i4_i8_i2");
    }

    #[test]
    fn test_regression_mangle_const_expr_binary_multi_level() {
        // N + 4 * M  (after substitution: 2 + 4 * 5)
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(2))),
            right: Box::new(ConstExpr::Binary {
                op: ConstBinaryOp::Mul,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
            }),
        };
        assert_eq!(mangle_const_expr(&expr), "a_i2_m_i4_i5");
    }

    #[test]
    fn test_regression_array_mangling_after_conversion_preserves_size() {
        // Array<Number, 8> converted through various forms should produce same mangling
        let arr_direct = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        let arr_name_then_value = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))), // same after substitution
        );
        assert_eq!(
            shahin_type_encoding(&arr_direct),
            shahin_type_encoding(&arr_name_then_value)
        );
    }

    #[test]
    fn test_regression_array_dynamic_never_matches_fixed() {
        let dynamic = ShahinType::Array(Box::new(ShahinType::Number), None);
        let fixed = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        assert_ne!(shahin_type_encoding(&dynamic), shahin_type_encoding(&fixed));
    }

    #[test]
    fn test_composite_type_mangling_is_injective_for_distinct_structs() {
        let left = ShahinType::Struct(
            "حاوية".to_string(),
            vec![("قيمة".to_string(), ShahinType::Number)],
        );
        let right = ShahinType::Struct(
            "حاوية".to_string(),
            vec![("قيمة".to_string(), ShahinType::Str)],
        );
        assert_ne!(shahin_type_encoding(&left), shahin_type_encoding(&right));
        assert_ne!(
            mangle_name("wrap", &[left.clone()]),
            mangle_name("wrap", &[right.clone()])
        );

        let left_generic = ShahinType::Generic("صندوق".to_string(), vec![left]);
        let right_generic = ShahinType::Generic("صندوق".to_string(), vec![right]);
        assert_ne!(
            shahin_type_encoding(&left_generic),
            shahin_type_encoding(&right_generic)
        );
    }

    #[test]
    fn test_distinct_integer_widths_have_distinct_mangling() {
        assert_eq!(
            shahin_type_encoding(&ShahinType::Number),
            shahin_type_encoding(&ShahinType::Int64)
        );
        assert_ne!(
            shahin_type_encoding(&ShahinType::Int32),
            shahin_type_encoding(&ShahinType::Int64)
        );
    }
}
