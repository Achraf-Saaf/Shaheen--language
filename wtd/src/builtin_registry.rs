//! # Builtin Registry (SSOT)
//!
//! Single source of truth for compiler-internal builtins, shared by:
//! - the legacy semantic pipeline (`crate::semantic::builtins` re-exports this),
//! - the Arena semantic pipeline (`SemanticArena::register_builtins`),
//! - the parity report classification.
//!
//! Two canonical tables are the SSOT:
//! - `builtin_ownership_signatures()` — every builtin name plus its parameter
//!   ownership list (the list length is the parameter count),
//! - `builtin_return_type_name(name)` — the builtin's return type as a name.
//!
//! Everything else (parameter counts, `is_builtin`, Arena `TypeId`s) is derived
//! from these two tables so there is exactly one definition site.

use crate::ownership::ParamOwnership;

// ==================== Standard Trait Metadata ====================

#[derive(Debug, Clone)]
pub struct StdTraitMeta {
    pub name: &'static str,
    pub has_default_impl: bool,
    pub is_object_safe: bool,
    pub methods: Vec<StdTraitMethodMeta>,
}

#[derive(Debug, Clone)]
pub struct StdTraitMethodMeta {
    pub name: &'static str,
    pub has_default_impl: bool,
    pub return_type: &'static str,
}

pub fn std_trait_metadata() -> Vec<StdTraitMeta> {
    vec![
        StdTraitMeta {
            name: "تصحيح",
            has_default_impl: true,
            is_object_safe: true,
            methods: vec![],
        },
        StdTraitMeta {
            name: "نسخ",
            has_default_impl: false,
            is_object_safe: true,
            methods: vec![StdTraitMethodMeta {
                name: "نسخة",
                has_default_impl: false,
                return_type: "unknown",
            }],
        },
        StdTraitMeta {
            name: "نسخ_مباشر",
            has_default_impl: true,
            is_object_safe: true,
            methods: vec![],
        },
        StdTraitMeta {
            name: "قابل_للطباعة",
            has_default_impl: false,
            is_object_safe: true,
            methods: vec![StdTraitMethodMeta {
                name: "طابق",
                has_default_impl: false,
                return_type: "string",
            }],
        },
        StdTraitMeta {
            name: "حذف",
            has_default_impl: true,
            is_object_safe: true,
            methods: vec![StdTraitMethodMeta {
                name: "حذف",
                has_default_impl: true,
                return_type: "void",
            }],
        },
    ]
}

// ==================== Builtin Function Ownership Signatures ====================

pub fn builtin_ownership_signatures() -> Vec<(&'static str, Vec<ParamOwnership>)> {
    vec![
        ("اضف", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
        ("احذف", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
        ("مصفوفه_اضف", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
        ("مصفوفه_عين", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy, ParamOwnership::Copy]),
        ("حجم", vec![ParamOwnership::Borrow]),
        ("مصفوفه_طول", vec![ParamOwnership::Borrow]),
        ("مصفوفه_احصل", vec![ParamOwnership::Borrow, ParamOwnership::Copy]),
        ("انشئ_قائمه", vec![]),
        ("مصفوفه_جديده", vec![]),
        ("جيب", vec![ParamOwnership::Copy]),
        ("جيب_تمام", vec![ParamOwnership::Copy]),
        ("ظل", vec![ParamOwnership::Copy]),
        ("جذر", vec![ParamOwnership::Copy]),
        ("اس", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("طول_النص", vec![ParamOwnership::Copy]),
        ("طول_نص", vec![ParamOwnership::Copy]),
        ("ربط_نصوص", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("عدد_الي_نص", vec![ParamOwnership::Copy]),
        ("قيمه_نص_المفرده", vec![]),
        ("مقارنه_نصوص", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("نص_فرعي", vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy]),
        ("نص_الي_عدد", vec![ParamOwnership::Copy]),
        ("منطقي_الي_نص", vec![ParamOwnership::Copy]),
        ("حرف_في_موضع", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("حرف_في_موضع_م", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("حرف_الي_نص", vec![ParamOwnership::Copy]),
        ("اطبع", vec![ParamOwnership::Copy]),
        ("ادخل", vec![ParamOwnership::Copy]),
        ("اطبع_نص", vec![ParamOwnership::Copy]),
        ("اطبع_رقم", vec![ParamOwnership::Copy]),
        ("اطبع_عدد", vec![ParamOwnership::Copy]),
        ("اطبع_عشري", vec![ParamOwnership::Copy]),
        ("هل_لاحقه", vec![ParamOwnership::Copy]),
        ("هل_حرف_معرف", vec![ParamOwnership::Copy]),
        ("هل_حرف_رقم", vec![ParamOwnership::Copy]),
        ("هل_حرف_نص", vec![ParamOwnership::Copy]),
        ("هل_حرف_منطقي", vec![ParamOwnership::Copy]),
        ("هل_نهايه_بيان", vec![ParamOwnership::Copy]),
        ("هل_بدايه_بيان", vec![ParamOwnership::Copy]),
        ("هل_بدايه_تعبير", vec![ParamOwnership::Copy]),
        ("هل_بدايه_تعبير_سبق", vec![ParamOwnership::Copy]),
        ("اولويه_المفرده", vec![ParamOwnership::Copy]),
    ]
}

// ==================== Builtin Function Return Type Names ====================

pub fn builtin_return_type_name(func_name: &str) -> &'static str {
    match func_name {
        "اطبع" | "ادخل" | "اضف" | "احذف" => "void",
        "اطبع_عشري" => "void",
        "انشئ_قائمه" => "array<number>",
        "حجم" | "طول_النص" | "مصفوفه_طول" => "number",
        "جيب" | "جيب_تمام" | "ظل" | "جذر" | "اس" => "float",
        "حرف_في_موضع" | "حرف_في_موضع_م" => "char",
        "حرف_الي_نص" => "string",
        "ربط_نصوص" => "string",
        "عدد_الي_نص" => "string",
        "مصفوفه_جديده" => "array<number>",
        "مصفوفه_اضف" => "array<number>",
        "مصفوفه_احصل" => "unknown",
        "مصفوفه_عين" => "void",
        "قيمه_نص_المفرده" => "string",
        "مقارنه_نصوص" => "boolean",
        "نص_فرعي" => "string",
        "نص_الي_عدد" => "number",
        "منطقي_الي_نص" => "string",
        "اطبع_نص" => "void",
        "اطبع_رقم" => "void",
        "اطبع_عدد" => "void",
        "هل_لاحقه" | "هل_حرف_معرف" | "هل_حرف_رقم" | "هل_حرف_نص" | "هل_حرف_منطقي" | "هل_نهايه_بيان" | "هل_بدايه_بيان" | "هل_بدايه_تعبير" | "هل_بدايه_تعبير_سبق" => "boolean",
        "اولويه_المفرده" => "number",
        _ => "unknown",
    }
}

// ==================== Derived API (consumed by arena + parity) ====================

/// A builtin's parameter count and return type name, derived from the two
/// canonical tables above.
#[derive(Debug, Clone)]
pub struct BuiltinDef {
    pub name: &'static str,
    pub param_count: usize,
    pub return_type: &'static str,
}

/// Every compiler builtin, derived from the canonical ownership table.
pub fn all_builtins() -> Vec<BuiltinDef> {
    builtin_ownership_signatures()
        .into_iter()
        .map(|(name, params)| BuiltinDef {
            name,
            param_count: params.len(),
            return_type: builtin_return_type_name(name),
        })
        .collect()
}

/// Is this name one of the compiler-internal builtins?
pub fn is_builtin(name: &str) -> bool {
    builtin_ownership_signatures().iter().any(|(n, _)| *n == name)
}

/// Parameter count for a builtin, if it is one.
pub fn param_count(name: &str) -> Option<usize> {
    builtin_ownership_signatures()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, params)| params.len())
}
