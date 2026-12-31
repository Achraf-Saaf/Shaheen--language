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

/// The 43 B31 surface names (clock / text / pointer / math), in the order their
/// runtime symbols are pinned by the B31 controls. Every name resolves through
/// `is_builtin`, `ast_to_mir::builtin_runtime_name` and
/// `builtin_return_type_name`.
pub const B31_SURFACE_NAMES: [&str; 43] = [
    "وقت_نص",
    "وقت_نص_ISO",
    "وقت_سنة",
    "وقت_شهر",
    "وقت_يوم",
    "وقت_ساعة",
    "وقت_دقيقة",
    "وقت_ثانية",
    "قياس_وقت_بداية",
    "قياس_وقت_نهاية",
    "نص_يبدأ_ب",
    "نص_ينتهي_ب",
    "نص_ابحث_من",
    "استبدال_كل",
    "نص_كرر",
    "نص_تقسيم",
    "نص_فاصل_إلى_أرقام",
    "عشري_إلى_نص",
    "نص_أكبر",
    "نص_أصغر",
    "نص_عكس_حالة",
    "نص_قص_بادئ",
    "نص_قص_نهاية",
    "نص_قص",
    "مؤشر_من",
    "مؤشر_إلى_عدد",
    "عشوائي_حرف",
    "مؤشر_احصل",
    "مؤشر_عين",
    "رياضيات_لوغاريتم",
    "رياضيات_لوغاريتم_عشرى",
    "رياضيات_تربيع",
    "رياضيات_مكعب",
    "رياضيات_واقعى",
    "رياضيات_عدد_صحيح",
    "رياضيات_تقريب_أسفل",
    "رياضيات_تقريب_أعلا",
    "رياضيات_اي",
    "رياضيات_أس_عشرى",
    "رياضيات_بي",
    "رياضيات_عشرى",
    "رياضيات_عشرى_دقيق",
    "رياضيات_لوغاريتم_أسس",
];

/// Fold an identifier the way the lexer does inside identifiers
/// (`أ|إ|آ→ا`, `ة→ه`, `ى→ي`). The stdlib authority stores declaration names
/// in this folded form, so a test witness spelled with taa-marbuta or a hamza
/// must be folded before it is looked up there.
pub fn lexer_fold_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '\u{0623}' | '\u{0625}' | '\u{0622}' => '\u{0627}',
            '\u{0629}' => '\u{0647}',
            '\u{0649}' => '\u{064A}',
            other => other,
        })
        .collect()
}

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

/// Post-B31 names whose arity is explicitly enforced from the ownership table.
/// Kept separate so the frozen B31 surface remains exactly 43 names.
pub const POST_B31_EXACT_ARITY_NAMES: [&str; 13] = [
    "رياضيات_جيب_تمام",
    "رياضيات_تجيب_تمام",
    "خيط_شغّل",
    "خيط_انتظر",
    "خليه_ملكيه_جديده",
    "خليه_ملكيه_اقفل",
    "خليه_ملكيه_اقفل_محاوله",
    "خليه_ملكيه_اقرا",
    "خليه_ملكيه_اكتب",
    "خليه_ملكيه_اضف",
    "خليه_ملكيه_افتح",
    "خليه_ملكيه_حرر",
    "خليه_ملكيه_صالحه",
];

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
            "مصفوفة_اضف_نص",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفة_أضف_نص",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Move],
        ),
        (
            "مصفوفه_اضف_نص",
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
        // Array growth changes the logical length without destroying existing
        // elements; the array is mutably borrowed and the requested length copied.
        (
            "مصفوفة_كبر",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_كبر",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        // B32: the in-place array algorithms. `عكس` and `دور` permute the
        // existing elements, so they take a mutable borrow and accept any
        // element type (a permutation never reads or rewrites the payload).
        // `رتب` and `ابحث` are defined only over `عدد` elements — the runtime
        // compares integer slots — so the analyzers reject any other element
        // type before lowering. All four names are lowered to `shahin_array_*`
        // and defined in `src/qamar/runtime.c`.
        ("مصفوفة_عكس", vec![ParamOwnership::MutBorrow]),
        ("مصفوفه_عكس", vec![ParamOwnership::MutBorrow]),
        ("مصفوفة_دور", vec![ParamOwnership::MutBorrow]),
        ("مصفوفه_دور", vec![ParamOwnership::MutBorrow]),
        (
            "مصفوفة_رتب",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_رتب",
            vec![ParamOwnership::MutBorrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_ابحث",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_ابحث",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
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
        ("مصفوفة_طول", vec![ParamOwnership::Borrow]),
        (
            "مصفوفه_احصل",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_احصل",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفة_مرجع",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        (
            "مصفوفه_مرجع",
            vec![ParamOwnership::Borrow, ParamOwnership::Copy],
        ),
        ("انشئ_قائمه", vec![]),
        ("مصفوفه_جديده", vec![ParamOwnership::Copy]),
        ("مصفوفة_جديدة", vec![ParamOwnership::Copy]),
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
        //     `تخصير_عنوان`) — the backend cannot deliver them.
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
        ("رياضيات_جيب_تمام", vec![ParamOwnership::Copy]),
        ("رياضيات_تجيب_تمام", vec![ParamOwnership::Copy]),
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
        ("ملف_موجود", vec![ParamOwnership::Copy]),
        ("مجلد_موجود", vec![ParamOwnership::Copy]),
        ("_يوجد_ملف_c", vec![ParamOwnership::Copy]),
        ("_يوجد_مجلد_c", vec![ParamOwnership::Copy]),
        ("_احذف_ملف_c", vec![ParamOwnership::Copy]),
        ("_انشئ_مجلد_c", vec![ParamOwnership::Copy]),
        ("_احصل_مسار_حالي_c", vec![]),
        (
            "_اكتب_كامل_c",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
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
        // B31 surface names
        ("وقت_نص", vec![ParamOwnership::Copy]),
        ("وقت_نص_ISO", vec![ParamOwnership::Copy]),
        ("وقت_سنة", vec![ParamOwnership::Copy]),
        ("وقت_شهر", vec![ParamOwnership::Copy]),
        ("وقت_يوم", vec![ParamOwnership::Copy]),
        ("وقت_ساعة", vec![ParamOwnership::Copy]),
        ("وقت_دقيقة", vec![ParamOwnership::Copy]),
        ("وقت_ثانية", vec![ParamOwnership::Copy]),
        ("قياس_وقت_بداية", vec![]),
        ("قياس_وقت_نهاية", vec![]),
        (
            "نص_يبدأ_ب",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "نص_ينتهي_ب",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "نص_ابحث_من",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "استبدال_كل",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("نص_كرر", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("نص_تقسيم", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        (
            "نص_فاصل_إلى_أرقام",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("عشري_إلى_نص", vec![ParamOwnership::Copy]),
        ("نص_أكبر", vec![ParamOwnership::Copy]),
        ("نص_أصغر", vec![ParamOwnership::Copy]),
        ("نص_عكس_حالة", vec![ParamOwnership::Copy]),
        ("نص_قص_بادئ", vec![ParamOwnership::Copy]),
        ("نص_قص_نهاية", vec![ParamOwnership::Copy]),
        ("نص_قص", vec![ParamOwnership::Copy]),
        ("مؤشر_من", vec![ParamOwnership::Copy]),
        ("نظام_عدد_وسائط", vec![]),
        ("نظام_وسيط", vec![ParamOwnership::Copy]),
        ("_اقرا_كامل_c", vec![ParamOwnership::Copy]),
        ("مؤشر_إلى_عدد", vec![ParamOwnership::Copy]),
        ("عشوائي_حرف", vec![]),
        ("مؤشر_احصل", vec![ParamOwnership::Copy]),
        ("مؤشر_عين", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("رياضيات_لوغاريتم", vec![ParamOwnership::Copy]),
        ("رياضيات_لوغاريتم_عشرى", vec![ParamOwnership::Copy]),
        ("رياضيات_تربيع", vec![ParamOwnership::Copy]),
        ("رياضيات_مكعب", vec![ParamOwnership::Copy]),
        ("رياضيات_واقعى", vec![ParamOwnership::Copy]),
        ("رياضيات_عدد_صحيح", vec![ParamOwnership::Copy]),
        ("رياضيات_تقريب_أسفل", vec![ParamOwnership::Copy]),
        ("رياضيات_تقريب_أعلا", vec![ParamOwnership::Copy]),
        ("رياضيات_اي", vec![]),
        (
            "رياضيات_أس_عشرى",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("رياضيات_بي", vec![]),
        ("رياضيات_عشرى", vec![ParamOwnership::Copy]),
        ("رياضيات_عشرى_دقيق", vec![ParamOwnership::Copy]),
        (
            "رياضيات_لوغاريتم_أسس",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("وقت_سنه", vec![ParamOwnership::Copy]),
        ("وقت_ساعه", vec![ParamOwnership::Copy]),
        ("وقت_دقيقه", vec![ParamOwnership::Copy]),
        ("وقت_ثانيه", vec![ParamOwnership::Copy]),
        ("قياس_وقت_بدايه", vec![]),
        ("قياس_وقت_نهايه", vec![]),
        (
            "نص_يبدا_ب",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "نص_فاصل_الي_ارقام",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("عشري_الي_نص", vec![ParamOwnership::Copy]),
        ("نص_اكبر", vec![ParamOwnership::Copy]),
        ("نص_اصغر", vec![ParamOwnership::Copy]),
        ("نص_عكس_حاله", vec![ParamOwnership::Copy]),
        ("نص_قص_نهايه", vec![ParamOwnership::Copy]),
        ("مؤشر_الي_عدد", vec![ParamOwnership::Copy]),
        ("رياضيات_لوغاريتم_عشري", vec![ParamOwnership::Copy]),
        ("رياضيات_واقعي", vec![ParamOwnership::Copy]),
        ("رياضيات_تقريب_اسفل", vec![ParamOwnership::Copy]),
        ("رياضيات_تقريب_اعلا", vec![ParamOwnership::Copy]),
        (
            "رياضيات_اس_عشري",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("رياضيات_عشري", vec![ParamOwnership::Copy]),
        ("رياضيات_عشري_دقيق", vec![ParamOwnership::Copy]),
        ("رياضيات_لوغاريتم_اسس", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        // B31 folded variants
        // P2/S2: UTF-8 glob pattern matching
        ("نص_يوافق", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        // P2/S3: Full file I/O (generation-checked opaque handles & UTF-8 paths)
        ("ملف_افتح", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("_فتح_ملف_c", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("_إغلاق_ملف_c", vec![ParamOwnership::Copy]),
        ("_اغلاق_ملف_c", vec![ParamOwnership::Copy]),
        ("_اقرأ_سطر_c", vec![ParamOwnership::Copy]),
        ("_اقرا_سطر_c", vec![ParamOwnership::Copy]),
        (
            "_اكتب_c",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("_اقرأ_كامل_c", vec![ParamOwnership::Copy]),
        ("ملف_اقرأ_كامل", vec![ParamOwnership::Copy]),
        ("ملف_اقرا_كامل", vec![ParamOwnership::Copy]),
        (
            "ملف_اكتب_كامل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("ملف_احذف", vec![ParamOwnership::Copy]),
        ("مجلد_أنشئ", vec![ParamOwnership::Copy]),
        ("مجلد_انشئ", vec![ParamOwnership::Copy]),
        ("مسار_التشغيل_الحالي", vec![]),
        ("ملف_أغلق", vec![ParamOwnership::Copy]),
        ("ملف_اغلق", vec![ParamOwnership::Copy]),
        ("ملف_اقرأ_سطر", vec![ParamOwnership::Copy]),
        ("ملف_اقرا_سطر", vec![ParamOwnership::Copy]),
        ("ملف_اكتب", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
        ("ملف_الحجم", vec![ParamOwnership::Copy]),
        // P2/S3: OS info and UTF-8 environment variables
        ("نظام_اسم", vec![]),
        ("نظام_مسار_العمل", vec![]),
        ("نظام_متغير_البيئة", vec![ParamOwnership::Copy]),
        ("نظام_متغير_البيئه", vec![ParamOwnership::Copy]),
        (
            "نظام_عيّن_متغير",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "نظام_عين_متغير",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("نظام_احذف_متغير", vec![ParamOwnership::Copy]),
        // P2/S4: Compact UTF-8 JSON runtime
        ("جيسون_حلل", vec![ParamOwnership::Copy]),
        ("جيسون_نص", vec![ParamOwnership::Copy]),
        ("جيسون_عدد", vec![ParamOwnership::Copy]),
        ("جيسون_عشري", vec![ParamOwnership::Copy]),
        ("جيسون_منطقي", vec![ParamOwnership::Copy]),
        ("جيسون_فارغ", vec![]),
        ("جيسون_نص_قيمة", vec![ParamOwnership::Copy]),
        ("جيسون_نص_قيمه", vec![ParamOwnership::Copy]),
        ("جيسون_مصفوفة_جديدة", vec![]),
        ("جيسون_مصفوفه_جديده", vec![]),
        (
            "جيسون_مصفوفة_أضف",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "جيسون_مصفوفه_اضف",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("جيسون_مصفوفة_طول", vec![ParamOwnership::Copy]),
        ("جيسون_مصفوفه_طول", vec![ParamOwnership::Copy]),
        (
            "جيسون_مصفوفة_احصل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "جيسون_مصفوفه_احصل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("جيسون_كائن_جديد", vec![]),
        (
            "جيسون_كائن_أضف",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        (
            "جيسون_كائن_اضف",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        ("جيسون_احصل_نوع", vec![ParamOwnership::Copy]),
        ("جيسون_احصل_عدد", vec![ParamOwnership::Copy]),
        ("جيسون_عدد_صحيح", vec![ParamOwnership::Copy]),
        ("جيسون_احصل_نص", vec![ParamOwnership::Copy]),
        (
            "جيسون_احصل_كائن",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "جيسون_كائن_موجود",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("جيسون_حذف", vec![ParamOwnership::Copy]),
        // P3/F2: Generation-checked TCP networking
        ("شبكة_استمع", vec![ParamOwnership::Copy]),
        ("شبكه_استمع", vec![ParamOwnership::Copy]),
        ("شبكة_منفذ", vec![ParamOwnership::Copy]),
        ("شبكه_منفذ", vec![ParamOwnership::Copy]),
        ("شبكة_اقبل", vec![ParamOwnership::Copy]),
        ("شبكه_اقبل", vec![ParamOwnership::Copy]),
        (
            "شبكة_وصل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكه_وصل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكة_أرسل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكه_ارسل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكة_استقبل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكه_استقبل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("شبكة_أغلق", vec![ParamOwnership::Copy]),
        ("شبكه_اغلق", vec![ParamOwnership::Copy]),
        // P3/F3: Safe synchronization primitives & thread metadata
        ("قفل_عدد_جديد", vec![ParamOwnership::Copy]),
        (
            "قفل_عدد_عين",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("قفل_عدد_احصل", vec![ParamOwnership::Copy]),
        (
            "قفل_عدد_أضف",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "قفل_عدد_اضف",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("قفل_عدد_حرر", vec![ParamOwnership::Copy]),
        ("خيط_عدد", vec![]),
        ("خيط_معرف", vec![]),
        // P3/F2–F3: socket timeout, bounded channel, and OS thread contention test
        (
            "شبكة_مهلة",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "شبكه_مهله",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("قناة_عدد_جديدة", vec![ParamOwnership::Copy]),
        ("قناه_عدد_جديده", vec![ParamOwnership::Copy]),
        (
            "قناة_عدد_أرسل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "قناه_عدد_ارسل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("قناة_عدد_استقبل", vec![ParamOwnership::Copy]),
        ("قناه_عدد_استقبل", vec![ParamOwnership::Copy]),
        ("قناة_عدد_طول", vec![ParamOwnership::Copy]),
        ("قناه_عدد_طول", vec![ParamOwnership::Copy]),
        ("قناة_عدد_أغلق", vec![ParamOwnership::Copy]),
        ("قناه_عدد_اغلق", vec![ParamOwnership::Copy]),
        ("قناة_عدد_حرر", vec![ParamOwnership::Copy]),
        ("قناه_عدد_حرر", vec![ParamOwnership::Copy]),
        (
            "خيط_اختبار_تزامن",
            vec![
                ParamOwnership::Copy,
                ParamOwnership::Copy,
                ParamOwnership::Copy,
            ],
        ),
        // P3/F2: OS threads (closure + numeric argument, opaque join handle)
        (
            "خيط_شغّل",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        ("خيط_انتظر", vec![ParamOwnership::Copy]),
        // P3/F3: ownership-guarded mutable cell (numeric tokens, Copy params)
        (
            "خليه_ملكيه_جديده",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_اقفل",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_اقفل_محاوله",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_اقرا",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_اكتب",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_اضف",
            vec![ParamOwnership::Copy, ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_افتح",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_حرر",
            vec![ParamOwnership::Copy],
        ),
        (
            "خليه_ملكيه_صالحه",
            vec![ParamOwnership::Copy],
        ),
    ]
}

/// Exact arity for B31 plus explicitly selected post-B31 names. The value is
/// always derived from the canonical ownership-signature table.
pub fn builtin_arity(func_name: &str) -> Option<usize> {
    let folded = lexer_fold_name(func_name);
    let has_exact_arity = B31_SURFACE_NAMES
        .iter()
        .chain(POST_B31_EXACT_ARITY_NAMES.iter())
        .any(|name| lexer_fold_name(name) == folded);
    if !has_exact_arity {
        return None;
    }

    builtin_ownership_signatures()
        .into_iter()
        .find(|(name, _)| lexer_fold_name(name) == folded)
        .map(|(_, ownership)| ownership.len())
}

/// Raw pointer dereference and write are only valid inside an explicit unsafe
/// block. Pointer/integer conversions remain safe opaque-handle operations.
pub fn builtin_requires_unsafe(func_name: &str) -> bool {
    matches!(
        lexer_fold_name(func_name).as_str(),
        "مؤشر_احصل" | "مؤشر_عين"
    )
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
        "حجم" | "طول_النص" | "طول_نص" | "مصفوفه_طول" | "مصفوفة_طول" => {
            "number"
        }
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
        "مصفوفه_اضف_نص" | "مصفوفة_اضف_نص" | "مصفوفة_أضف_نص" => {
            "void"
        }
        "مصفوفه_اضف_نقل" | "مصفوفة_اضف_نقل" | "مصفوفة_أضف_نقل" => {
            "void"
        }
        "مصفوفه_احصل" | "مصفوفة_احصل" => "unknown",
        "مصفوفه_مرجع" | "مصفوفة_مرجع" => "pointer",
        "مصفوفه_عين" | "مصفوفة_عين" => "void",
        "مصفوفة_كبر" | "مصفوفه_كبر" => "void",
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
        "مصفوفة_عكس" | "مصفوفة_دور" | "مصفوفة_رتب" => "void",
        "مصفوفه_عكس" | "مصفوفه_دور" | "مصفوفه_رتب" => "void",
        "مصفوفة_ابحث" | "مصفوفه_ابحث" => "number",
        "قيمه_نص_المفرده" => "string",
        // strcmp contract: 0 = equal, so the result is a number, never a boolean.
        "مقارنه_نصوص" => "number",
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
        | "رياضيات_جيب_تمام"
        | "رياضيات_تجيب_تمام"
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
        "وقت_الحالي" | "وقت_حالي_ملي" | "نظام_عدد_وسائط" => "number",
        "وقت_نوم" => "void",
        "عشوائي_بذره" | "عشوائي_بذرة" => "void",
        "عشوائي_عشري" => "float",
        "عشوائي_صحيح" => "number",
        "وقت_نص"
        | "وقت_نص_ISO"
        | "استبدال_كل"
        | "نص_كرر"
        | "عشري_إلى_نص"
        | "نص_أكبر"
        | "نص_أصغر"
        | "نص_عكس_حالة"
        | "نص_قص_بادئ"
        | "نص_قص_نهاية"
        | "نص_قص"
        | "نظام_وسيط"
        | "_اقرا_كامل_c"
        | "_احصل_مسار_حالي_c" => "string",
        "وقت_سنة"
        | "وقت_شهر"
        | "وقت_يوم"
        | "وقت_ساعة"
        | "وقت_دقيقة"
        | "وقت_ثانية"
        | "قياس_وقت_بداية"
        | "قياس_وقت_نهاية"
        | "نص_ابحث_من"
        | "مؤشر_إلى_عدد"
        | "مؤشر_احصل"
        | "رياضيات_واقعى" => "number",
        "_يوجد_ملف_c" | "_يوجد_مجلد_c" => "number",
        "ملف_موجود" | "مجلد_موجود" => "boolean",
        "نص_يبدأ_ب" | "نص_ينتهي_ب" | "رياضيات_عدد_صحيح" => "boolean",
        "نص_تقسيم" => "array<string>",
        "نص_فاصل_إلى_أرقام" => "array<number>",
        "مؤشر_من" => "pointer",
        "عشوائي_حرف" => "char",
        "مؤشر_عين" => "void",
        "رياضيات_لوغاريتم"
        | "رياضيات_لوغاريتم_عشرى"
        | "رياضيات_تربيع"
        | "رياضيات_مكعب"
        | "رياضيات_تقريب_أسفل"
        | "رياضيات_تقريب_أعلا"
        | "رياضيات_اي"
        | "رياضيات_أس_عشرى"
        | "رياضيات_بي"
        | "رياضيات_عشرى"
        | "رياضيات_عشرى_دقيق"
        | "رياضيات_لوغاريتم_أسس" => "float",
        "وقت_سنه"
        | "وقت_ساعه"
        | "وقت_دقيقه"
        | "وقت_ثانيه"
        | "قياس_وقت_بدايه"
        | "قياس_وقت_نهايه"
        | "مؤشر_الي_عدد"
        | "رياضيات_واقعي" => "number",
        "نص_يبدا_ب" => "boolean",
        "نص_فاصل_الي_ارقام" => "array<number>",
        "عشري_الي_نص" | "نص_اكبر" | "نص_اصغر" | "نص_عكس_حاله" | "نص_قص_نهايه" => {
            "string"
        }
        "رياضيات_لوغاريتم_عشري"
        | "رياضيات_تقريب_اسفل"
        | "رياضيات_تقريب_اعلا"
        | "رياضيات_اس_عشري"
        | "رياضيات_عشري"
        | "رياضيات_عشري_دقيق"
        | "رياضيات_لوغاريتم_اسس" => "float",
        // P2/S2: UTF-8 glob pattern matching
        "نص_يوافق" => "boolean",
        // P2/S3: Full file I/O & OS/env
        "ملف_افتح"
        | "_فتح_ملف_c"
        | "_إغلاق_ملف_c"
        | "_اغلاق_ملف_c"
        | "_اكتب_c"
        | "ملف_أغلق"
        | "ملف_اغلق"
        | "ملف_اكتب"
        | "ملف_الحجم"
        | "نظام_عيّن_متغير"
        | "نظام_عين_متغير"
        | "نظام_احذف_متغير" => "number",
        "_اقرأ_سطر_c"
        | "_اقرا_سطر_c"
        | "_اقرأ_كامل_c"
        | "ملف_اقرأ_كامل"
        | "ملف_اقرا_كامل"
        | "ملف_اقرأ_سطر"
        | "ملف_اقرا_سطر"
        | "مسار_التشغيل_الحالي"
        | "نظام_اسم"
        | "نظام_مسار_العمل"
        | "نظام_متغير_البيئة"
        | "نظام_متغير_البيئه" => "string",
        "ملف_اكتب_كامل" | "ملف_احذف" | "مجلد_أنشئ" | "مجلد_انشئ" => "pointer",
        // P2/S4: Compact UTF-8 JSON runtime
        "جيسون_حلل"
        | "جيسون_عدد"
        | "جيسون_عشري"
        | "جيسون_منطقي"
        | "جيسون_فارغ"
        | "جيسون_نص_قيمة"
        | "جيسون_نص_قيمه"
        | "جيسون_مصفوفة_جديدة"
        | "جيسون_مصفوفه_جديده"
        | "جيسون_مصفوفة_احصل"
        | "جيسون_مصفوفه_احصل"
        | "جيسون_كائن_جديد"
        | "جيسون_احصل_كائن" => "pointer",
        "جيسون_نص" | "جيسون_احصل_نص" => "string",
        "جيسون_مصفوفة_طول"
        | "جيسون_مصفوفه_طول"
        | "جيسون_احصل_نوع"
        | "جيسون_احصل_عدد"
        | "جيسون_عدد_صحيح"
        | "جيسون_كائن_موجود" => "number",
        "جيسون_مصفوفة_أضف"
        | "جيسون_مصفوفه_اضف"
        | "جيسون_كائن_أضف"
        | "جيسون_كائن_اضف"
        | "جيسون_حذف" => "void",
        // P3/F2: Generation-checked TCP networking
        "شبكة_استمع"
        | "شبكه_استمع"
        | "شبكة_منفذ"
        | "شبكه_منفذ"
        | "شبكة_اقبل"
        | "شبكه_اقبل"
        | "شبكة_وصل"
        | "شبكه_وصل"
        | "شبكة_أرسل"
        | "شبكه_ارسل"
        | "شبكة_أغلق"
        | "شبكه_اغلق" => "number",
        "شبكة_استقبل" | "شبكه_استقبل" => "string",
        // P3/F3: Safe synchronization primitives & thread metadata
        "قفل_عدد_جديد" => "pointer",
        "قفل_عدد_عين" | "قفل_عدد_حرر" => "void",
        "قفل_عدد_احصل"
        | "قفل_عدد_أضف"
        | "قفل_عدد_اضف"
        | "خيط_عدد"
        | "خيط_معرف"
        | "شبكة_مهلة"
        | "شبكه_مهله"
        | "قناة_عدد_أرسل"
        | "قناه_عدد_ارسل"
        | "قناة_عدد_استقبل"
        | "قناه_عدد_استقبل"
        | "قناة_عدد_طول"
        | "قناه_عدد_طول"
        | "خيط_اختبار_تزامن"
        // P3/F2: OS threads
        | "خيط_شغّل"
        | "خيط_انتظر"
        // P3/F3: ownership-guarded cell API
        | "خليه_ملكيه_جديده"
        | "خليه_ملكيه_اقفل"
        | "خليه_ملكيه_اقفل_محاوله"
        | "خليه_ملكيه_اقرا"
        | "خليه_ملكيه_اكتب"
        | "خليه_ملكيه_اضف"
        | "خليه_ملكيه_افتح"
        | "خليه_ملكيه_حرر"
        | "خليه_ملكيه_صالحه" => "number",
        "قناة_عدد_جديدة" | "قناه_عدد_جديده" => "pointer",
        "قناة_عدد_أغلق" | "قناه_عدد_اغلق" | "قناة_عدد_حرر" | "قناه_عدد_حرر" => "void",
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

pub fn is_string_push(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name).replace('أ', "ا") == "مصفوفة_اضف_نص"
}

/// B32: `مصفوفة_رتب` and `مصفوفة_ابحث` compare raw integer element slots, so
/// they are defined for `مصفوفة<عدد>` only. `عكس` and `دور` permute slots and
/// keep every element type. Centralised so both analyzers classify the pair
/// identically instead of string-matching it twice.
pub fn is_numeric_only_array_algorithm(name: &str) -> bool {
    matches!(lexer_fold_name(name).as_str(), "مصفوفه_رتب" | "مصفوفه_ابحث")
}

/// String-element move-append builtin (`مصفوفة_اضف_نص`): moves an owned
/// string element into an array, transferring ownership. Centralised here so
/// semantic_arena does not string-match the callee.
pub fn is_string_move_append(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name).replace('أ', "ا") == "مصفوفة_اضف_نص"
}

/// Polymorphic array builtins: their return/element type derives from the
/// first argument rather than the (hardcoded `number`) registry entry.
/// Centralised here so visit_call_expression does not string-match the
/// callee; the builtin_registry_return_type path alone cannot express this
/// dependence on an argument type, so the special case remains, but the
/// name classification lives in one place.
pub fn is_polymorphic_array_push(name: &str) -> bool {
    let n = crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase();
    n == "مصفوفة_اضف"
}

pub fn is_polymorphic_array_get(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase()
        == "مصفوفة_احصل"
}

/// The borrowing read counterpart of `مصفوفة_احصل`: yields `&T` (a view of the
/// array slot) instead of a shallow duplicate, so it is safe for owning
/// elements. Lowers to `shahin_array_element_handle`.
pub fn is_polymorphic_array_get_ref(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase()
        == "مصفوفة_مرجع"
}

pub fn is_polymorphic_array_set(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase()
        == "مصفوفة_عين"
}

/// `مصفوفة_جديدة` (new array) — its element type is inferred from the
/// assignment target / first argument rather than a fixed registry entry.
pub fn is_polymorphic_array_new(name: &str) -> bool {
    crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase()
        == "مصفوفة_جديدة"
}

/// For polymorphic array builtins that take a *value* argument of the array's
/// element type, returns the 0-based index of that value argument. Returns
/// `None` for builtins with no such value argument (e.g. get/new).
pub fn polymorphic_value_arg_index(name: &str) -> Option<usize> {
    let n = crate::trait_checker::normalize_arabic_name(name)
        .replace('أ', "ا")
        .to_lowercase();
    match n.as_str() {
        "مصفوفة_اضف" => Some(1),
        "مصفوفة_عين" => Some(2),
        _ => None,
    }
}

/// Parameter count for a builtin, if it is one.
pub fn param_count(name: &str) -> Option<usize> {
    builtin_ownership_signatures()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, params)| params.len())
}
