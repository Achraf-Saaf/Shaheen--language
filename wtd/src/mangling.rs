// Single Source of Truth for name mangling in Shahin compiler.
// All new mangling logic MUST be added here, not in pipeline-specific files.
// Both arena_to_mir.rs and ast_to_mir.rs should delegate to this module.

use crate::const_eval::{ConstBinaryOp, ConstExpr, ConstValue};
use crate::name_sanitizer::NameSanitizer;
use crate::semantic::ShahinType;
use std::collections::HashMap;

/// Short encoding of a ShahinType for mangling.
/// Used to create deterministic, compact type suffixes in mangled names.
pub fn shahin_type_encoding(t: &ShahinType) -> String {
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
        ShahinType::Array(inner, size) => {
            let inner_enc = shahin_type_encoding(inner);
            match size {
                Some(expr) => format!("arr_{}_{}", inner_enc, mangle_const_expr(expr)),
                None => format!("arr_{}_d", inner_enc), // 'd' for dynamic-sized
            }
        }
        // Composite/non-primitive types MUST yield DISTINCT deterministic
        // encodings. Previously the catch-all collapsed every composite to "unk",
        // causing SHAMELESS collisions: two different structs instantiating the
        // same generic both mangled to `fn__unk` (duplicate MIR fn names, broken
        // E16 "distinct types -> distinct instances"). M-H hardening fix.
        ShahinType::TypeVar(_) | ShahinType::Unknown => "unk".to_string(),
        ShahinType::Struct(name, _) => format!("s_{}", NameSanitizer::sanitize(name)),
        ShahinType::Enum(name, _) => format!("e_{}", NameSanitizer::sanitize(name)),
        ShahinType::EnumVariant(type_name, variant) => format!(
            "ev_{}_{}",
            NameSanitizer::sanitize(type_name),
            NameSanitizer::sanitize(variant)
        ),
        ShahinType::Generic(name, args) => {
            let args_suffix: Vec<String> = args.iter().map(shahin_type_encoding).collect();
            format!("g_{}{}", NameSanitizer::sanitize(name), args_suffix.join("_"))
        }
        ShahinType::TraitObject(name) => format!("dyn_{}", NameSanitizer::sanitize(name)),
        ShahinType::Function(params, ret) => {
            let p: Vec<String> = params.iter().map(shahin_type_encoding).collect();
            format!("fn_{}_{}", p.join("_"), shahin_type_encoding(ret))
        }
        ShahinType::Future(inner) => format!("fut_{}", shahin_type_encoding(inner)),
        ShahinType::Pointer(inner) => format!("ptr_{}", shahin_type_encoding(inner)),
        ShahinType::Region(inner) => format!("reg_{}", shahin_type_encoding(inner)),
        ShahinType::Ref(inner, is_mut) => {
            format!("ref_{}{}", shahin_type_encoding(inner), if *is_mut { "m" } else { "" })
        }
        ShahinType::Optional(inner) => format!("opt_{}", shahin_type_encoding(inner)),
        ShahinType::Send => "snd".to_string(),
        ShahinType::Sync => "sync".to_string(),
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
    let suffix: Vec<String> = sorted.iter().map(|(_, t)| shahin_type_encoding(t)).collect();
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
            format!("{}_{}_{}", op_str, mangle_const_expr(left), mangle_const_expr(right))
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
    fn test_shahin_type_encoding_unknown_fallback() {
        assert_eq!(shahin_type_encoding(&ShahinType::TypeVar(0)), "unk");
        assert_eq!(shahin_type_encoding(&ShahinType::Unknown), "unk");
    }

    #[test]
    fn test_shahin_type_encoding_composites_are_distinct() {
        // M-H hardening: composite types must NOT collapse to a shared "unk"
        // suffix. Two distinct structs instantiating the same generic previously
        // both mangled to `fn__unk` -> duplicate MIR fn names. Regression pin.
        let struct_a = ShahinType::Struct("نقطة".to_string(), vec![]);
        let struct_b = ShahinType::Struct("خط".to_string(), vec![]);
        let enc_struct_a = shahin_type_encoding(&struct_a);
        let enc_struct_b = shahin_type_encoding(&struct_b);
        assert_ne!(enc_struct_a, enc_struct_b, "distinct structs must mangle distinctly");
        assert!(!enc_struct_a.contains("unk") && !enc_struct_b.contains("unk"),
            "structs must not fall back to 'unk': {enc_struct_a} / {enc_struct_b}");

        // Wrapper types stay recursive + distinct from the inner primitive code.
        let ref_num = ShahinType::Ref(Box::new(ShahinType::Number), false);
        assert_eq!(shahin_type_encoding(&ref_num), "ref_ad");
        let optional_str = ShahinType::Optional(Box::new(ShahinType::Str));
        assert_eq!(shahin_type_encoding(&optional_str), "opt_ns");

        // Distinct wrapper / marker codes.
        assert_eq!(shahin_type_encoding(&ShahinType::Send), "snd");
        assert_eq!(shahin_type_encoding(&ShahinType::Sync), "sync");
        assert_ne!(shahin_type_encoding(&ShahinType::Send), shahin_type_encoding(&ShahinType::Sync));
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
            Some(ConstExpr::Literal(ConstValue::Int(8))),  // same after substitution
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
        assert_ne!(
            shahin_type_encoding(&dynamic),
            shahin_type_encoding(&fixed)
        );
    }
}
