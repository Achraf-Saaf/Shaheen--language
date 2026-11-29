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
        (
            "احذف",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_اضف",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفة_اضف",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفة_أضف",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفه_اضف_نقل",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفة_اضف_نقل",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفة_أضف_نقل",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفه_عين",
            vec![
                ParamOwnership::MutBorrow,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفة_عين",
            vec![
                ParamOwnership::MutBorrow,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفة_أزل",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_ازل",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_أدرج",
            vec![
                ParamOwnership::MutBorrow,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفه_ادرج",
            vec![
                ParamOwnership::MutBorrow,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        // B20 (#68/#21, D67): the 2D array surface. Every one of these names is
        // lowered to a `shahin_array2d_*` symbol and defined in
        // `src/qamar/runtime.c`, but none was registered, so both front ends
        // rejected every 2D program (legacy: E30010; arena: undefined name) --
        // the surface was dead. `جديدة` allocates (Copy dimensions in, owning
        // handle out), `عيّن` mutates through a fresh borrow of the handle
        // B20 measured: typing the handle as `array<number>` made drop
        // elaboration free the 2D block with the 1D release (heap corruption at
        // exit, 0xc0000374). The documented allocator boundary (spec 04 §3.6)
        // is the honest model: the handle is a raw address -- Copy, never
        // dropped implicitly -- and `حرر` is an explicit release, exactly like
        // `تحرير`. Ownership of a 2D handle is therefore OUT of this slice
        // (declared, A1.2); the element bounds are what B20 proves.
        // Spellings are listed in both the canonical (ة/أ) and lexer-folded
        // (ه/ا) forms because the signature lookup uses the folded name.
        (
            "مصفوفة_ثنائية_جديدة",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_ثنائيه_جديده",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_ثنائية_عيّن",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفه_ثنائيه_عيّن",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفة_ثنائية_احصل",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "مصفوفه_ثنائيه_احصل",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("مصفوفة_ثنائية_صفوف", vec![ParamOwnership::Copy]),
        ("مصفوفه_ثنائيه_صفوف", vec![ParamOwnership::Copy]),
        ("مصفوفة_ثنائية_أعمدة", vec![ParamOwnership::Copy]),
        ("مصفوفه_ثنائيه_اعمده", vec![ParamOwnership::Copy]),
        ("مصفوفة_ثنائية_حرر", vec![ParamOwnership::Copy]),
        ("مصفوفه_ثنائيه_حرر", vec![ParamOwnership::Copy]),
        // B17 (#68, D41): the public array release. `Move` states what the call
        // does — it consumes the container — and the return type is `void`. The
        // front-end axis only records the declaration; the consumption itself is
        // retired in drop elaboration and judged by the ownership gate
        // (D42-D44). This is what moves the name off the E20024 side.
        ("مصفوفة_حرر", vec![ParamOwnership::Move]),
        ("مصفوفه_حرر", vec![ParamOwnership::Move]),
        ("حجم", vec![ParamOwnership::Borrow]),
        // Allocator entry points. The result is a raw `مؤشر` address (spec
        // 04_ownership.md §3.6): Copy, aliases freely, and is never destroyed
        // implicitly. Which side owns the returned memory is an FFI-boundary
        // property (SAFE_FFI_CONTRACT INV-FFI-12); release is always an
        // explicit allocator call, never a scope drop.
        ("حجز", vec![ParamOwnership::Copy]),
        ("خصص_ذاكرة", vec![ParamOwnership::Copy]),
        ("خصص_ذاكره", vec![ParamOwnership::Copy]),
        // Release entry points (`ast_to_mir::builtin_runtime_name` maps all of
        // these to `shahin_free`). They were missing from this table, so every
        // call reached E30010 ("ownership signature missing") even though the
        // lowering side supports them. The handle is a Copy raw pointer
        // (§3.6), so release classifies it as Copy: the call does not move the
        // local and never triggers an implicit drop.
        ("تحرير", vec![ParamOwnership::Copy]),
        ("حرر_ذاكرة", vec![ParamOwnership::Copy]),
        ("حرر_ذاكره", vec![ParamOwnership::Copy]),
        ("ذاكرة_أرجع", vec![ParamOwnership::Copy]),
        ("ذاكرة_ارجع", vec![ParamOwnership::Copy]),
        ("ذاكره_ارجع", vec![ParamOwnership::Copy]),
        // The rest of the documented memory API (`src/stdlib/ذاكرة.sha`).
        // Every one of these names is mapped to a runtime symbol by
        // `ast_to_mir::builtin_runtime_name`, but without an entry here each
        // intrinsic call stopped at E30010 before reaching the runtime. All
        // parameters are Copy: the handles are raw pointers (§3.6), and the
        // byte counts are plain numbers.
        ("ذاكرة_احصل", vec![ParamOwnership::Copy]),
        ("ذاكره_احصل", vec![ParamOwnership::Copy]),
        (
            "نسخ_ذاكرة",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "نسخ_ذاكره",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "ذاكرة_انسخ",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "ذاكره_انسخ",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "ذاكرة_إعادة",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "ذاكرة_اعادة",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "ذاكره_اعاده",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "ذاكرة_امحح",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "ذاكره_امحح",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "ذاكرة_قارن",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "ذاكره_قارن",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("مصفوفه_طول", vec![ParamOwnership::Borrow]),
        (
            "مصفوفه_احصل",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_احصل",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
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
        // `shahin_str_merge(a, b)` concatenates and then FREES `a`. The handle
        // stays `ParamOwnership::Copy`: a string operand is a pointer, and a
        // fact-less `Move` at a builtin call is a UAM false Move. The transfer
        // is physical anyway — the backend passes a local handle by pointer
        // (only a literal argument is `shahin_strdup`-ed) — so the caller-side
        // drop is retired by the lowering (`mark_consumed_allocator_args`), the
        // NLL pass skips the local, and the DROP obligation exempts it.
        ("نص_دمج", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("عدد_الي_نص", vec![ParamOwnership::Copy]),
        ("قيمه_نص_المفرده", vec![]),
        (
            "مقارنه_نصوص",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "نص_فرعي",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("نص_الي_عدد", vec![ParamOwnership::Copy]),
        ("منطقي_الي_نص", vec![ParamOwnership::Copy]),
        (
            "حرف_في_موضع",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "حرف_في_موضع_م",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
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
        // ── Runtime-backed stdlib API (AO-STDLIB-EXTERN-AUTHORITY-01) ─────
        //
        // Every name below has BOTH a lowering mapping in
        // `ast_to_mir::builtin_runtime_name` AND a real definition in
        // `src/qamar/runtime.c` (measured, `.temp/probe57/extern_authority.txt`).
        // They were still unusable: the legacy path rejected every call with
        // E30010 ("ownership signature missing") and the arena reported
        // `متغير غير معرّف`, even though the backend could execute them.
        //
        // Parameter modes follow the existing string/primitive convention:
        // `Copy`. A string operand is a pointer, and a fact-less `Move` at a
        // builtin call is a false move; these callees only read their inputs.
        //
        // Deliberately NOT registered here:
        //   * `نص_حرر` — a release entry point with no front-end release model.
        //     (`مصفوفة_حرر` is registered ABOVE since B17 / #68: it consumes a
        //     whole array place, drop elaboration retires that place, and the
        //     ownership gate diagnoses every later use of it.)
        //   * `قاموس_*` — the dictionary API has no lowering for `قاموس_حرر`;
        //     registering it would leak by construction until Task #28 models
        //     the container and its release.
        //   * the 84 declarations with no lowering mapping (e.g.
        //     `مصفوفة_كبر`) — the backend cannot deliver them.
        ("نص_ابحث", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        (
            "استبدال_نص",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("نص_الي_عشري", vec![ParamOwnership::Copy]),
        ("نص_إلى_عشري", vec![ParamOwnership::Copy]),
        ("نص_فارغ", vec![ParamOwnership::Copy]),
        ("نص_نسخ", vec![ParamOwnership::Copy]),
        ("رياضيات_جيب", vec![ParamOwnership::Copy]),
        ("رياضيات_تجيب", vec![ParamOwnership::Copy]),
        ("رياضيات_ظل", vec![ParamOwnership::Copy]),
        ("رياضيات_جذر", vec![ParamOwnership::Copy]),
        ("رياضيات_مطلق", vec![ParamOwnership::Copy]),
        (
            "رياضيات_اس",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "رياضيات_أس",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("رياضيات_ادني", vec![ParamOwnership::Copy]),
        ("رياضيات_أدنى", vec![ParamOwnership::Copy]),
        ("رياضيات_اقصي", vec![ParamOwnership::Copy]),
        ("رياضيات_أقصى", vec![ParamOwnership::Copy]),
        ("رياضيات_تقريب", vec![ParamOwnership::Copy]),
        ("وقت_الحالي", vec![]),
        ("وقت_حالي_ملي", vec![]),
        ("وقت_نوم", vec![ParamOwnership::Copy]),
        ("عشوائي_بذره", vec![ParamOwnership::Copy]),
        ("عشوائي_بذرة", vec![ParamOwnership::Copy]),
        ("عشوائي_عشري", vec![]),
        (
            "عشوائي_صحيح",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
    ]
}

// ==================== Builtin Function Return Type Names ====================

pub fn builtin_return_type_name(func_name: &str) -> &'static str {
    match func_name {
        "اطبع" | "ادخل" | "اضف" | "احذف" => "void",
        // B17 (#68, D41): an explicit array release returns nothing. Without
        // this entry the call result would type as `unknown`.
        "مصفوفة_حرر" | "مصفوفه_حرر" => "void",
        "اطبع_عشري" => "void",
        "انشئ_قائمه" => "array<number>",
        "حجم" | "طول_النص" | "مصفوفه_طول" => "number",
        "جيب" | "جيب_تمام" | "ظل" | "جذر" | "اس" => "float",
        "حرف_في_موضع" | "حرف_في_موضع_م" => "char",
        "حرف_الي_نص" => "string",
        "ربط_نصوص" | "نص_دمج" => "string",
        "عدد_الي_نص" => "string",
        "مصفوفه_جديده" | "مصفوفة_جديدة" => "array<number>",
        // Raw, non-owning address (spec 04_ownership.md §3.6): the allocator
        // result is Copy and is never destroyed by the scope sweep.
        "حجز" | "خصص_ذاكرة" | "خصص_ذاكره" => "pointer",
        // Explicit release returns nothing; without this entry the call's
        // result type is `unknown`, which the ownership signature lookup used
        // to reject before it ever reached lowering.
        "تحرير" | "حرر_ذاكرة" | "حرر_ذكره" | "ذاكرة_أرجع" | "ذاكرة_ارجع" | "ذاكره_ارجع" => {
            "void"
        }
        // Remaining documented memory API: acquire/reallocate return raw
        // addresses, the byte operations return nothing, and the comparison
        // yields the runtime `i1` (spelled `منطقي` at the language level).
        "ذاكرة_احصل" | "ذاكره_احصل" => "pointer",
        "ذاكرة_إعادة" | "ذاكرة_اعادة" | "ذاكره_اعاده" => "pointer",
        "نسخ_ذاكرة" | "نسخ_ذاكره" | "ذاكرة_انسخ" | "ذاكره_انسخ" => {
            "void"
        }
        "ذاكرة_امحح" | "ذاكره_امحح" => "void",
        "ذاكرة_قارن" | "ذاكره_قارن" => "boolean",
        "مصفوفه_اضف" | "مصفوفة_اضف" | "مصفوفة_أضف" => "array<number>",
        "مصفوفه_اضف_نقل" | "مصفوفة_اضف_نقل" | "مصفوفة_أضف_نقل" => {
            "void"
        }
        "مصفوفه_احصل" | "مصفوفة_احصل" => "unknown",
        "مصفوفه_عين" | "مصفوفة_عين" => "void",
        "مصفوفة_أزل" | "مصفوفه_ازل" | "مصفوفة_أدرج" | "مصفوفه_ادرج" => {
            "void"
        }
        // B20 (D67): the 2D surface's return types. The allocating entry point
        // yields the same opaque array handle spelling the 1D allocation uses,
        // so a 2D handle is typed like any other raw array handle; the readers
        // yield `number` and the mutators `void`.
        "مصفوفة_ثنائية_جديدة" | "مصفوفه_ثنائيه_جديده" => {
            "pointer"
        }
        "مصفوفة_ثنائية_صفوف"
        | "مصفوفه_ثنائيه_صفوف"
        | "مصفوفة_ثنائية_أعمدة"
        | "مصفوفه_ثنائيه_اعمده"
        | "مصفوفة_ثنائية_احصل"
        | "مصفوفه_ثنائيه_احصل" => "number",
        "مصفوفة_ثنائية_عيّن" | "مصفوفه_ثنائيه_عيّن" => "void",
        "مصفوفة_ثنائية_حرر" | "مصفوفه_ثنائيه_حرر" => "void",
        "قيمه_نص_المفرده" => "string",
        "مقارنه_نصوص" => "boolean",
        "نص_فرعي" => "string",
        "نص_الي_عدد" => "number",
        "منطقي_الي_نص" => "string",
        "اطبع_نص" => "void",
        "اطبع_رقم" => "void",
        "اطبع_عدد" => "void",
        "هل_لاحقه"
        | "هل_حرف_معرف"
        | "هل_حرف_رقم"
        | "هل_حرف_نص"
        | "هل_حرف_منطقي"
        | "هل_نهايه_بيان"
        | "هل_بدايه_بيان"
        | "هل_بدايه_تعبير"
        | "هل_بدايه_تعبير_سبق" => "boolean",
        "اولويه_المفرده" => "number",
        // Runtime-backed stdlib API (AO-STDLIB-EXTERN-AUTHORITY-01). The
        // return type is what the arena uses to type the call result and what
        // the legacy analyzer reads at the call site, so a registered name
        // without an entry here would return `unknown`.
        "نص_ابحث" => "number",
        "استبدال_نص" => "string",
        "نص_الي_عشري" | "نص_إلى_عشري" => "float",
        "نص_فارغ" => "boolean",
        "نص_نسخ" => "string",
        "رياضيات_جيب"
        | "رياضيات_تجيب"
        | "رياضيات_ظل"
        | "رياضيات_جذر"
        | "رياضيات_مطلق"
        | "رياضيات_اس"
        | "رياضيات_أس"
        | "رياضيات_ادني"
        | "رياضيات_أدنى"
        | "رياضيات_اقصي"
        | "رياضيات_أقصى"
        | "رياضيات_تقريب" => "float",
        "وقت_الحالي" | "وقت_حالي_ملي" => "number",
        "وقت_نوم" => "void",
        "عشوائي_بذره" | "عشوائي_بذرة" => "void",
        "عشوائي_عشري" => "float",
        "عشوائي_صحيح" => "number",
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
    builtin_ownership_signatures()
        .iter()
        .any(|(n, _)| *n == name)
}

pub fn is_numeric_move_append(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name).replace('أ', "ا") == "مصفوفة_اضف_نقل"
}

/// Parameter count for a builtin, if it is one.
pub fn param_count(name: &str) -> Option<usize> {
    builtin_ownership_signatures()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, params)| params.len())
}
