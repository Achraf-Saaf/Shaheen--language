// المحلل الدلالي المُحسّن لمترجم لغة شاهين
// Enhanced Semantic Analyzer for Shahin Compiler

pub mod builtins;
pub mod diagnostics;

pub use builtins::{builtin_ownership_signatures, builtin_return_type_name, std_trait_metadata};
pub use diagnostics::{SemanticError, SemanticErrorType};

use crate::ast::*;
use crate::closure_capture::ClosureCaptureAnalyzer;
use crate::const_eval::{ConstExpr, ConstValue};
use crate::diagnostic::{error_codes, ErrorCode};
use crate::ownership::{
    BorrowKind, FunctionOwnershipSignature, LocalId, OwnershipSystem, ParamOwnership,
};
use std::collections::{HashMap, HashSet};

// ==================== Type Classification for MIR ====================

/// Classification of types for ownership purposes (mirrors mir::TypeKind)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SemanticTypeKind {
    /// Copy type - value is copied when assigned
    Copy,
    /// Move type - value is moved when assigned  
    Move,
    /// Reference type - borrowed pointer
    Reference,
    /// Primitive type - can be copied
    Primitive,
}

// ==================== نظام التخصيص (من شاهين) ====================

/// أوضاع التخصيص والتحكم في الذاكرة
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AllocationMode {
    /// الوضع الآمن الافتراضي - مثل Rust
    Safe,

    /// الوضع غير الآمن - تحكم يدوي كامل
    Unsafe,

    /// الوضع الهجين - آمن مع خيارات التحكم
    Hybrid {
        allow_stack_allocation: bool,
        allow_manual_free: bool,
        enable_borrow_checking: bool,
    },

    /// الوضع المحسّن للسرعة القصوى
    Performance {
        prefer_stack: bool,
        enable_arenas: bool,
        enable_pools: bool,
        stack_size_limit: usize,
    },
}

impl Default for AllocationMode {
    fn default() -> Self {
        AllocationMode::Safe
    }
}

/// أنواع العمر للمتغيرات
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lifetime {
    /// ثابت للبرنامج كله
    Static,
    /// يعيش داخل الدالة
    Function,
    /// يعيش داخل كتلة
    Block,
    /// مؤقت للتعبيرات
    Temporary,
    /// يدوي (Unsafe)
    Manual,
}

impl Default for Lifetime {
    fn default() -> Self {
        Lifetime::Function
    }
}

/// حالة الهروب للمتغيرات
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EscapeStatus {
    /// لا يهرب - يمكن تخصيصه على المكدس
    NoEscape,
    /// يهرب - يجب تخصيصه على Heap
    Escapes,
}

impl Default for EscapeStatus {
    fn default() -> Self {
        EscapeStatus::NoEscape
    }
}

// ==================== Source Location Tracking ====================
// Note: Using Span and Position from crate::ast

// ==================== Type System ====================

/// أنواع البيانات الأساسية في لغة شاهين
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ShahinType {
    Number,                                     // عدد صحيح (سيتم اعتباره Int64 افتراضياً)
    Float,                                      // عدد عشري (سيتم اعتباره Float64 افتراضياً)
    Int32,                                      // عدد صحيح 32 بت
    Int64,                                      // عدد صحيح 64 بت
    Float32,                                    // عدد عشري 32 بت
    Float64,                                    // عدد عشري 64 بت
    Boolean,                                    // منطقي
    Char,                                       // حرف (Unicode scalar value - 32bit)
    Byte,                                       // بايت (8-bit unsigned integer)
    Str,                                        // نص
    Void,                                       // فارغ
    Function(Vec<ShahinType>, Box<ShahinType>), // دالة (معاملات، نوع الإرجاع)
    /// Function pointer originating from an extern declaration. Calling it is unsafe.
    UnsafeFunction(Vec<ShahinType>, Box<ShahinType>),
    Future(Box<ShahinType>),                   // نوع مستقبلي (async)
    Array(Box<ShahinType>, Option<ConstExpr>), // مصفوفة (مع حجم ثابت اختياري للـ const generic)
    Pointer(Box<ShahinType>),                  // مؤشر
    Ref(Box<ShahinType>, bool),                // استعارة (نوع، mutable)
    Optional(Box<ShahinType>),                 // نوع اختياري (nullable) - Null Safety
    Struct(String, Vec<(String, ShahinType)>), // هيكل (الاسم، قائمة الحقول المرتبة)
    Enum(String, Vec<EnumVariantInfo>),        // تعداد (اسم، معلومات المتغيرات)
    EnumVariant(String, String),               // متغير تعداد (اسم النوع، اسم المتغير)
    TypeVar(usize),                            // متغير نوع للاستدلال (Type Inference)
    Generic(String, Vec<ShahinType>),          // نوع عام مثل Pair<T, U>
    // Thread Safety markers (similar to Rust's Send/Sync)
    Send, // نوع آمن للنقل بين الخيوط
    Sync, // نوع آمن للمشاركة بين الخيوط
    // Region-based memory management
    Region(Box<ShahinType>), // نوع مُدار بواسطة region
    // Trait object for dynamic dispatch (I10)
    TraitObject(String), // dyn Trait
    Unknown,             // غير معروف
}

/// AO-LEGACY-PATTERN-BINDING-LOST-01 — one source of truth for the builtin
/// option/result name families used while binding pattern arms.
///
/// The parser spells `بعض(ص)`/`لا_شئ` with `enum_name:"خيار"` and `نجاح(ق)`/`فشل(خ)`
/// with `نتيجه` (`parser.rs`), while this layer can carry the same value as
/// `Optional(inner)`, as `Generic("خيار", [T])`, or as an instantiated
/// `Enum("نتيجة<عدد, نص>", ..)` — including the hamza spelling the type table
/// uses. Comparing only the raw strings rejected 6 valid arms as
/// "نمط التعداد 'نتيجه' لا يتطابق مع النوع المطبوق 'نتيجة'". The accepted
/// spellings are the same sets `arena_to_mir.rs` (`builtin_variant_discriminant`)
/// and `match_checker.rs` apply on the arena path.
fn type_base_name(name: &str) -> &str {
    name.split('<').next().unwrap_or(name).trim()
}

fn is_builtin_option_name(name: &str) -> bool {
    matches!(
        type_base_name(name),
        "خيار" | "اختياري" | "option" | "Option"
    )
}

fn is_builtin_result_name(name: &str) -> bool {
    matches!(
        type_base_name(name),
        "نتيجه" | "نتيجة" | "result" | "Result"
    )
}

/// The type an `اذا دع` (if-let) binding sees, under the rule the arena path
/// already documents (IFLET-01): `خيار<T>` narrows to `T`, `نتيجه<T, _>` narrows
/// to `T`, an unresolved type stays unresolved, and anything else is not a
/// bindable option/result shape. `Err(())` is the caller's signal to reject
/// rather than to bind the whole value — binding a non-option would silently
/// accept `اذا دع س = 5`.
fn narrowed_iflet_type(t: &ShahinType) -> Result<Option<ShahinType>, ()> {
    match t {
        ShahinType::Optional(inner) => Ok(Some((**inner).clone())),
        ShahinType::Unknown | ShahinType::TypeVar(_) => Ok(None),
        ShahinType::Generic(base, params) if is_builtin_result_name(base) => {
            Ok(params.first().cloned())
        }
        ShahinType::Generic(base, params) if is_builtin_option_name(base) => {
            Ok(params.first().cloned())
        }
        ShahinType::Enum(name, variants) if is_builtin_result_name(name) => variants
            .iter()
            .find(|v| matches!(v.name.as_str(), "نجاح" | "نجحت" | "ok" | "Ok" | "success"))
            .and_then(|v| v.fields.first())
            .map(|(_, ty)| Ok(Some(ty.clone())))
            .unwrap_or(Ok(None)),
        // A user enum is not an option/result; a registered builtin enum without
        // a recognizable success payload still narrows to "unknown" rather than
        // inventing a type.
        ShahinType::Enum(name, variants) if is_builtin_option_name(name) => variants
            .iter()
            .find(|v| matches!(v.name.as_str(), "بعض" | "some" | "Some"))
            .and_then(|v| v.fields.first())
            .map(|(_, ty)| Ok(Some(ty.clone())))
            .unwrap_or(Ok(None)),
        _ => Err(()),
    }
}

/// RC2 (spec/03_operators.md §3.1): الفئة العددية المسموحة لمشغّل `+`.
/// مطابقة تماماً لتعريف `ArenaTypeKind::is_numeric` في المسار الثاني.
fn is_numeric_for_add(ty: &ShahinType) -> bool {
    matches!(
        ty,
        ShahinType::Number
            | ShahinType::Float
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Byte
            | ShahinType::Char
    )
}

/// معلومات متغير التعداد
/// Recursively substitute TypeVar IDs in a ShahinType using the provided mapping.
/// This is the canonical TypeVar substitution function for I8.2 (Full Type Substitution).
/// It walks the entire ShahinType tree and replaces any TypeVar(id) with the
/// corresponding concrete type from `typevar_map`. Non-TypeVar types are cloned.
pub fn substitute_type_vars_in_type(
    ty: &ShahinType,
    typevar_map: &std::collections::HashMap<usize, ShahinType>,
) -> ShahinType {
    match ty {
        ShahinType::TypeVar(id) => typevar_map.get(id).cloned().unwrap_or_else(|| ty.clone()),
        ShahinType::Function(params, ret) => {
            let mapped_params: Vec<ShahinType> = params
                .iter()
                .map(|p| substitute_type_vars_in_type(p, typevar_map))
                .collect();
            let mapped_ret = substitute_type_vars_in_type(ret, typevar_map);
            ShahinType::Function(mapped_params, Box::new(mapped_ret))
        }
        ShahinType::UnsafeFunction(params, ret) => {
            let mapped_params: Vec<ShahinType> = params
                .iter()
                .map(|p| substitute_type_vars_in_type(p, typevar_map))
                .collect();
            let mapped_ret = substitute_type_vars_in_type(ret, typevar_map);
            ShahinType::UnsafeFunction(mapped_params, Box::new(mapped_ret))
        }
        ShahinType::Future(inner) => {
            ShahinType::Future(Box::new(substitute_type_vars_in_type(inner, typevar_map)))
        }
        ShahinType::Array(inner, const_expr) => ShahinType::Array(
            Box::new(substitute_type_vars_in_type(inner, typevar_map)),
            const_expr.clone(),
        ),
        ShahinType::Pointer(inner) => {
            ShahinType::Pointer(Box::new(substitute_type_vars_in_type(inner, typevar_map)))
        }
        ShahinType::Ref(inner, is_mut) => ShahinType::Ref(
            Box::new(substitute_type_vars_in_type(inner, typevar_map)),
            *is_mut,
        ),
        ShahinType::Optional(inner) => {
            ShahinType::Optional(Box::new(substitute_type_vars_in_type(inner, typevar_map)))
        }
        ShahinType::Struct(name, fields) => {
            let mapped_fields: Vec<(String, ShahinType)> = fields
                .iter()
                .map(|(fname, fty)| {
                    (
                        fname.clone(),
                        substitute_type_vars_in_type(fty, typevar_map),
                    )
                })
                .collect();
            ShahinType::Struct(name.clone(), mapped_fields)
        }
        ShahinType::Enum(name, variants) => {
            let mapped_variants: Vec<EnumVariantInfo> = variants
                .iter()
                .map(|v| {
                    let mapped_fields: Vec<(Option<String>, ShahinType)> = v
                        .fields
                        .iter()
                        .map(|(oname, oty)| {
                            (
                                oname.clone(),
                                substitute_type_vars_in_type(oty, typevar_map),
                            )
                        })
                        .collect();
                    EnumVariantInfo {
                        name: v.name.clone(),
                        fields: mapped_fields,
                        discriminant: v.discriminant,
                    }
                })
                .collect();
            ShahinType::Enum(name.clone(), mapped_variants)
        }
        ShahinType::Generic(name, args) => {
            let mapped_args: Vec<ShahinType> = args
                .iter()
                .map(|a| substitute_type_vars_in_type(a, typevar_map))
                .collect();
            ShahinType::Generic(name.clone(), mapped_args)
        }
        ShahinType::Region(inner) => {
            ShahinType::Region(Box::new(substitute_type_vars_in_type(inner, typevar_map)))
        }
        ShahinType::TraitObject(trait_name) => ShahinType::TraitObject(trait_name.clone()),
        // All primitive types and others: return as-is
        _ => ty.clone(),
    }
}

/// معلومات متغير التعداد
#[derive(Debug, Clone)]
pub struct EnumVariantInfo {
    pub name: String,
    pub fields: Vec<(Option<String>, ShahinType)>, // قائمة الحقول (اسم اختياري، نوع)
    pub discriminant: i64,                         // القيمة المميزة (معرف التفرع)
}

impl PartialEq for EnumVariantInfo {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.fields == other.fields
    }
}

impl Eq for EnumVariantInfo {}

impl std::hash::Hash for EnumVariantInfo {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.fields.hash(state);
    }
}

/// معلومات حقل الهيكل مع الإزاحة (Offset)
#[derive(Debug, Clone)]
pub struct StructFieldInfo {
    pub name: String,
    pub field_type: ShahinType,
    pub offset: u64,  // الإزاحة من بداية الهيكل في الذاكرة
    pub index: usize, // رقم الحقل (0، 1، 2، ...)
}

/// معلومات المعامل العام (Generic Parameter)
pub use crate::trait_checker::GenericParamInfo;

/// خريطة الإزاحات للهيكل (اسم الحقل -> إزاحة)
pub type StructOffsetMap = HashMap<String, u64>;

impl ShahinType {
    pub fn is_builtin_collection_name(name: &str) -> bool {
        let normalized = crate::trait_checker::normalize_arabic_name(name).to_lowercase();
        matches!(normalized.as_str(), "قائمة" | "list" | "متجه" | "متجة" | "vector" | "vec" | "طابور" | "queue" | "deque" | "خريطة" | "map")
    }

    pub fn is_builtin_collection_type(name: &str, arity: usize) -> bool {
        let normalized = crate::trait_checker::normalize_arabic_name(name).to_lowercase();
        (matches!(normalized.as_str(), "قائمة" | "list" | "متجه" | "متجة" | "vector" | "vec" | "طابور" | "queue" | "deque") && arity == 1)
            || (matches!(normalized.as_str(), "خريطة" | "map") && arity == 2)
    }

    pub fn is_builtin_collection(&self) -> bool {
        match self {
            ShahinType::Generic(name, params) => {
                Self::is_builtin_collection_type(name, params.len())
            }
            _ => false,
        }
    }

    /// P2/S1 fail-closed: a builtin collection annotated with an unresolved
    /// (`Unknown`) element/key/value type is rejected explicitly instead of
    /// being silently accepted as a Move collection.
    pub fn has_unknown_collection_param(&self) -> bool {
        match self {
            ShahinType::Generic(name, params)
                if Self::is_builtin_collection_type(name, params.len()) =>
            {
                params.iter().any(|param| {
                    matches!(param, ShahinType::Unknown) || param.has_unknown_collection_param()
                })
            }
            _ => false,
        }
    }

    /// Whether an array slot of this type holds the VALUE itself, so the slot
    /// address is a valid referent for `&م[i]`.
    ///
    /// Boxed aggregates (structs, enums, optionals) and nested array handles
    /// store a POINTER in the slot; handing that slot address out as `&T`
    /// gives the callee a `T*` that actually points at a pointer word
    /// (AO-ARENA-BOXED-ELEMENT-BORROW-01, measured: heap corruption and a
    /// garbage read). The same list the legacy carrier has always used to
    /// decide which element borrows it can name.
    pub fn is_inline_array_element(&self) -> bool {
        matches!(
            self,
            ShahinType::Str
                | ShahinType::Number
                | ShahinType::Int64
                | ShahinType::Char
                | ShahinType::Float
                | ShahinType::Float64
                | ShahinType::Float32
        )
    }

    /// حساب حجم النوع بالبايتات
    pub fn get_size(&self) -> u64 {
        match self {
            ShahinType::Number => 8, // i64
            ShahinType::Float => 8,  // f64
            ShahinType::Int32 => 4,
            ShahinType::Int64 => 8,
            ShahinType::Float32 => 4,
            ShahinType::Float64 => 8,
            ShahinType::Boolean => 1,
            ShahinType::Char => 4, // Unicode scalar value (32-bit)
            ShahinType::Byte => 1, // 8-bit unsigned integer
            ShahinType::Str => 8,  // Pointer to string
            ShahinType::Void => 0,
            ShahinType::Array(..) => {
                // Arrays are represented as { pointer, length } struct
                // pointer (8 bytes) + length (8 bytes) = 16 bytes
                // This allows dynamic sizing and proper bounds checking
                16
            }
            ShahinType::Pointer(_) => 8,
            ShahinType::Ref(_, _) => 8,    // Reference is a pointer
            ShahinType::Optional(_) => 16, // Optional is a struct with: { value, is_some }
            ShahinType::Struct(_, fields) => {
                // Calculate struct size (with padding)
                let mut size = 0u64;
                for (_, field_type) in fields {
                    let field_size = field_type.get_size();
                    // Align to field size
                    size = (size + field_size - 1) & !(field_size - 1);
                    size += field_size;
                }
                size
            }
            ShahinType::Enum(_, variants) => {
                // Enum size = size of tag (i64) + size of largest payload
                let mut max_payload_size = 0u64;
                for variant in variants {
                    let mut payload_size = 0u64;
                    for (_, field_type) in &variant.fields {
                        let field_size = field_type.get_size();
                        payload_size = (payload_size + field_size - 1) & !(field_size - 1);
                        payload_size += field_size;
                    }
                    if payload_size > max_payload_size {
                        max_payload_size = payload_size;
                    }
                }
                8 + max_payload_size // 8 bytes for tag + payload
            }
            ShahinType::TraitObject(_) => {
                // Trait object is 2 pointers: data_ptr + vtable_ptr
                16
            }
            _ => 8, // Default to 8 bytes (pointer size)
        }
    }

    /// حساب الإزاحة المثلى للحقل (مع المحاذاة)
    pub fn calculate_offset(&self, field_index: usize) -> u64 {
        match self {
            ShahinType::Struct(_, fields) => {
                let mut offset = 0u64;
                for (i, (_, field_type)) in fields.iter().enumerate() {
                    if i == field_index {
                        return offset;
                    }
                    let field_size = field_type.get_size();
                    // Align offset to field size
                    offset = (offset + field_size - 1) & !(field_size - 1);
                    offset += field_size;
                }
                offset
            }
            _ => 0,
        }
    }
}

impl std::fmt::Display for ShahinType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShahinType::Number | ShahinType::Int64 => write!(f, "عدد"),
            ShahinType::Int32 => write!(f, "عدد32"),
            ShahinType::Float | ShahinType::Float64 => write!(f, "عدد عشري"),
            ShahinType::Float32 => write!(f, "عدد عشري32"),
            ShahinType::Boolean => write!(f, "منطقي"),
            ShahinType::Char => write!(f, "حرف"),
            ShahinType::Byte => write!(f, "بايت"),
            ShahinType::Str => write!(f, "نص"),
            ShahinType::Void => write!(f, "فارغ"),
            ShahinType::Function(params, ret) => {
                write!(f, "دالة(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", p)?;
                }
                write!(f, ") -> {}", ret)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                write!(f, "غير_آمن دالة(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", p)?;
                }
                write!(f, ") -> {}", ret)
            }
            ShahinType::Future(t) => write!(f, "مستقبل[{}]", t),
            ShahinType::Array(t, _) => write!(f, "مصفوفة[{}]", t),
            ShahinType::Pointer(t) => write!(f, "مؤشر[{}]", t),
            ShahinType::Ref(t, mutable) => {
                let prefix = if *mutable { "&متحرك " } else { "&" };
                write!(f, "{}{}", prefix, t)
            }
            ShahinType::Optional(t) => write!(f, "اختياري[{}]", t),
            ShahinType::Struct(name, fields) => {
                write!(f, "هيكل {} {{", name)?;
                for (i, (fname, ty)) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}: {}", fname, ty)?;
                }
                write!(f, "}}")
            }
            ShahinType::Enum(name, variants) => {
                write!(f, "نوع {} {{ ", name)?;
                for (i, var) in variants.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", var.name)?;
                    if !var.fields.is_empty() {
                        write!(f, "(")?;
                        for (j, (fname, fty)) in var.fields.iter().enumerate() {
                            if j > 0 {
                                write!(f, ", ")?;
                            }
                            if let Some(n) = fname {
                                write!(f, "{}: ", n)?;
                            }
                            write!(f, "{}", fty)?;
                        }
                        write!(f, ")")?;
                    }
                }
                write!(f, " }}")
            }
            ShahinType::EnumVariant(enum_name, variant_name) => {
                write!(f, "{}::{}", enum_name, variant_name)
            }
            ShahinType::TypeVar(id) => write!(f, "T{}", id),
            ShahinType::Generic(name, params) => {
                write!(f, "{}<", name)?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", p)?;
                }
                write!(f, ">")
            }
            ShahinType::Send => write!(f, "~ Send"),
            ShahinType::Sync => write!(f, "~ Sync"),
            ShahinType::Region(t) => write!(f, "منطقة[{}]", t),
            ShahinType::TraitObject(trait_name) => write!(f, "dyn {}", trait_name),
            ShahinType::Unknown => write!(f, "غير معروف"),
        }
    }
}

impl ShahinType {
    /// استخراج innermost type من أنواع generics
    /// مثال: حاوية<عدد> -> عدد، Pair<حاوية<نص>, عدد> -> عدد
    pub fn extract_innermost(&self) -> &ShahinType {
        match self {
            ShahinType::Struct(_, fields) => {
                // إذا كان هناك حقل واحد، استخرج innermost type منه
                if let Some((_, first_field_type)) = fields.first() {
                    return first_field_type.extract_innermost();
                }
                self
            }
            ShahinType::Generic(_, params) => {
                // إذا كان هناك معامل واحد، استخرج innermost type منه
                if let Some(first_param) = params.first() {
                    return first_param.extract_innermost();
                }
                self
            }
            _ => self,
        }
    }

    /// Check if type is Optional
    pub fn is_optional(&self) -> bool {
        matches!(self, ShahinType::Optional(_))
    }

    /// Get inner type of Optional, if this is an Optional
    pub fn get_optional_inner(&self) -> Option<Box<ShahinType>> {
        match self {
            ShahinType::Optional(inner) => Some(inner.clone()),
            _ => None,
        }
    }

    /// Check if type is Send (can be safely transferred between threads)
    /// By default, primitives are Send. Structs are Send if all fields are Send.
    pub fn is_send_safe(&self) -> bool {
        match self {
            // Primitives are always Send-safe
            ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Str
            | ShahinType::Void => true,

            // Functions are Send if they have no captured state
            // (simplified - treat as false for safety)
            ShahinType::Function(_, _) | ShahinType::UnsafeFunction(_, _) => false,

            // Futures are Send if their output is Send
            ShahinType::Future(inner) => inner.is_send_safe(),

            // Arrays are Send if element type is Send
            ShahinType::Array(inner, _) => inner.is_send_safe(),

            // Pointers are Send if the pointed-to type is Send
            ShahinType::Pointer(inner) => inner.is_send_safe(),

            // References are Send if the referenced type is Send
            ShahinType::Ref(inner, _) => inner.is_send_safe(),

            // Optionals are Send if inner type is Send
            ShahinType::Optional(inner) => inner.is_send_safe(),

            // Structs are Send if all fields are Send
            ShahinType::Struct(_, fields) => fields.iter().all(|(_, ty)| ty.is_send_safe()),

            // Enums are Send if all variants' fields are Send
            ShahinType::Enum(_, variants) => variants
                .iter()
                .all(|v| v.fields.iter().all(|(_, ty)| ty.is_send_safe())),
            ShahinType::EnumVariant(_, _) => true,

            // Type variables - assume unsafe by default (need explicit bounds)
            ShahinType::TypeVar(_) | ShahinType::Generic(_, _) => false,

            // Send/Sync marker types
            ShahinType::Send | ShahinType::Sync => true,

            // Region types - assume unsafe for now
            ShahinType::Region(_) => false,

            // Trait objects - assume Send if the trait is Send (simplified)
            ShahinType::TraitObject(_) => true,

            // Unknown - can't determine
            ShahinType::Unknown => false,
        }
    }

    /// Check if type is Sync (can be safely shared between threads)
    /// By default, primitives are Sync. Structs are Sync if all fields are Sync.
    pub fn is_sync_safe(&self) -> bool {
        match self {
            // Primitives are always Sync-safe
            ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Str
            | ShahinType::Void => true,

            // Functions are not Sync (they have captured state)
            ShahinType::Function(_, _) | ShahinType::UnsafeFunction(_, _) => false,

            // Futures are Sync if their output is Sync
            ShahinType::Future(inner) => inner.is_sync_safe(),

            // Arrays are Sync if element type is Sync
            ShahinType::Array(inner, _) => inner.is_sync_safe(),

            // Pointers are Sync if the pointed-to type is Sync
            ShahinType::Pointer(inner) => inner.is_sync_safe(),

            // References are Sync if the referenced type is Sync AND immutable
            ShahinType::Ref(inner, false) => inner.is_sync_safe(),
            ShahinType::Ref(_, true) => false, // mutable references are not Sync

            // Optionals are Sync if inner type is Sync
            ShahinType::Optional(inner) => inner.is_sync_safe(),

            // Structs are Sync if all fields are Sync
            ShahinType::Struct(_, fields) => fields.iter().all(|(_, ty)| ty.is_sync_safe()),

            // Enums are Sync if all variants' fields are Sync
            ShahinType::Enum(_, variants) => variants
                .iter()
                .all(|v| v.fields.iter().all(|(_, ty)| ty.is_sync_safe())),
            ShahinType::EnumVariant(_, _) => true,

            // Type variables - assume unsafe by default
            ShahinType::TypeVar(_) | ShahinType::Generic(_, _) => false,

            // Send/Sync marker types
            ShahinType::Send | ShahinType::Sync => true,

            // Region types - assume unsafe for now
            ShahinType::Region(_) => false,

            // Trait objects - assume Sync if the trait is Sync (simplified)
            ShahinType::TraitObject(_) => true,

            // Unknown - can't determine
            ShahinType::Unknown => false,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(
            self,
            ShahinType::Number
                | ShahinType::Int32
                | ShahinType::Int64
                | ShahinType::Float
                | ShahinType::Float32
                | ShahinType::Float64
        )
    }

    pub fn is_boolean(&self) -> bool {
        matches!(self, ShahinType::Boolean)
    }

    pub fn is_primitive(&self) -> bool {
        matches!(
            self,
            ShahinType::Number
                | ShahinType::Int32
                | ShahinType::Int64
                | ShahinType::Float
                | ShahinType::Float32
                | ShahinType::Float64
                | ShahinType::Boolean
                | ShahinType::Char
                | ShahinType::Byte
                | ShahinType::Void
                | ShahinType::Str
                | ShahinType::Pointer(_)
                | ShahinType::Ref(_, _)
        )
    }

    fn needs_drop_for_collection_access(&self) -> bool {
        match self {
            // Spec 04_ownership.md §3.6: a raw pointer owns nothing; only heap
            // owners (strings, arrays, aggregates containing them) need drop.
            ShahinType::Pointer(..) => false,
            ShahinType::Str | ShahinType::Array(..) => true,
            ShahinType::Struct(_, fields) => fields
                .iter()
                .any(|(_, field_type)| field_type.needs_drop_for_collection_access()),
            ShahinType::Enum(_, variants) => variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|(_, field_type)| field_type.needs_drop_for_collection_access())
            }),
            ShahinType::Optional(inner) => inner.needs_drop_for_collection_access(),
            ShahinType::Generic(name, params) => {
                ShahinType::is_builtin_collection_type(name, params.len())
                    || params
                        .iter()
                        .any(ShahinType::needs_drop_for_collection_access)
            }
            ShahinType::TypeVar(_) | ShahinType::Unknown => true,
            _ => false,
        }
    }

    pub fn string(&self) -> String {
        format!("{}", self)
    }

    /// Check if type is Region-managed
    pub fn is_region(&self) -> bool {
        matches!(self, ShahinType::Region(_))
    }

    /// Get inner type of Region
    pub fn get_region_inner(&self) -> Option<Box<ShahinType>> {
        match self {
            ShahinType::Region(inner) => Some(inner.clone()),
            _ => None,
        }
    }

    /// Convert ShahinType to SemanticTypeKind for MIR
    /// This bridges the semantic type system with MIR's type classification
    pub fn to_type_kind(&self) -> SemanticTypeKind {
        match self {
            // Primitive types - can be copied
            ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Void => SemanticTypeKind::Primitive,

            // Strings are Move (they point to heap-allocated data)
            // Copy would cause aliasing bugs where modifying one string affects another
            ShahinType::Str => SemanticTypeKind::Move,

            // References are reference types
            ShahinType::Ref(_, _) => SemanticTypeKind::Reference,

            // Arrays - elements determine behavior
            ShahinType::Array(..) => SemanticTypeKind::Move,

            // Raw pointers - a non-owning address (spec §3.6): Copy, no drop.
            ShahinType::Pointer(_) => SemanticTypeKind::Copy,

            // Optionals - move semantics
            ShahinType::Optional(_) => SemanticTypeKind::Move,

            // Functions - move semantics
            ShahinType::Function(_, _) | ShahinType::UnsafeFunction(_, _) => SemanticTypeKind::Move,

            // Futures - move semantics
            ShahinType::Future(_) => SemanticTypeKind::Move,

            // Structs - move semantics
            ShahinType::Struct(_, _) => SemanticTypeKind::Move,

            // Enums - move semantics
            ShahinType::Enum(_, _) | ShahinType::EnumVariant(_, _) => SemanticTypeKind::Move,

            // Type variables and generics - assume move for safety
            ShahinType::TypeVar(_) | ShahinType::Generic(_, _) => SemanticTypeKind::Move,

            // Send/Sync markers
            ShahinType::Send | ShahinType::Sync => SemanticTypeKind::Copy,

            // Region types
            ShahinType::Region(_) => SemanticTypeKind::Move,

            // Trait objects - move semantics (contain vtable + data)
            ShahinType::TraitObject(_) => SemanticTypeKind::Move,

            // Unknown - assume move
            ShahinType::Unknown => SemanticTypeKind::Move,
        }
    }
}

// ==================== Scope Management ====================

/// نطاق متغير
#[derive(Clone)]
struct Variable {
    var_type: ShahinType,
    escape_status: EscapeStatus,
}

/// نطاق (Scope) مع دعم التداخل الهرمي
/// ملاحظة: تتبع نقل الملكية يتم عبر OwnershipSystem في SemanticAnalyzer
/// I11.0.5 Phase 4.4A.2: Canonical identity-based tracking using LocalId
#[derive(Clone)]
pub struct Scope {
    // Legacy: String-based lookup (kept for diagnostics and transitional code)
    variables: HashMap<String, Variable>,
    // Canonical: LocalId-based tracking (INV-MD36: no semantic decision on raw String)
    variables_by_id: HashMap<LocalId, Variable>,
    next_local_id: usize, // Counter for generating LocalIds
    parent: Option<Box<Scope>>,
}

impl Scope {
    fn new() -> Self {
        Self {
            variables: HashMap::new(),
            variables_by_id: HashMap::new(),
            next_local_id: 0,
            parent: None,
        }
    }

    fn new_child(parent: Box<Scope>) -> Self {
        Self {
            variables: HashMap::new(),
            variables_by_id: HashMap::new(),
            next_local_id: 0,
            parent: Some(parent),
        }
    }

    /// Define a variable and return its LocalId
    /// I11.0.5 Phase 4.4A.2: Returns LocalId for canonical identity tracking
    fn define(&mut self, name: String, var_type: ShahinType) -> Result<LocalId, String> {
        if self.variables.contains_key(&name) {
            return Err(format!("المتغير '{}' معرّف مسبقاً", name));
        }
        let local_id = self.next_local_id;
        self.next_local_id += 1;

        let variable = Variable {
            var_type,
            escape_status: EscapeStatus::default(),
        };

        self.variables.insert(name.clone(), variable.clone());
        self.variables_by_id.insert(local_id, variable);
        Ok(local_id)
    }

    /// Replace an existing variable's type (or insert if absent).
    /// Used to upgrade a Pass-0 pre-registered stub with the real signature.
    fn redefine(&mut self, name: String, var_type: ShahinType) {
        if let Some(v) = self.variables.get_mut(&name) {
            v.var_type = var_type;
        } else {
            let _ = self.define(name, var_type);
        }
    }

    fn get(&self, name: &str) -> Option<ShahinType> {
        self.variables
            .get(name)
            .map(|v| v.var_type.clone())
            .or_else(|| self.parent.as_ref().and_then(|p| p.get(name)))
    }

    /// Check if variable exists in this scope only (legacy String-based)
    fn contains_immediate(&self, name: &str) -> bool {
        self.variables.contains_key(name)
    }

    /// Set escape status for a variable (legacy String-based)
    fn set_escape_status(&mut self, name: &str, status: EscapeStatus) {
        if let Some(v) = self.variables.get_mut(name) {
            v.escape_status = status;
        } else if let Some(parent) = self.parent.as_mut() {
            parent.set_escape_status(name, status);
        }
    }

    fn contains(&self, name: &str) -> bool {
        self.variables.contains_key(name)
            || self
                .parent
                .as_ref()
                .map(|p| p.contains(name))
                .unwrap_or(false)
    }

}

// ==================== Registration Queue Types ====================

/// A single pending function registration, queued before flush to
/// SemanticArena. Registration is an Event, not Storage — this struct
/// exists only in the transient buffer between Producer and Arena.
/// Stores raw ShahinType data; TypeId conversion happens at flush time.
pub struct PendingFunctionRegistration {
    pub name: String,
    pub params: Vec<ShahinType>,
    pub return_type: ShahinType,
}

// ==================== Semantic Analyzer ====================

/// المحلل الدلالي المُحسّن - يعمل على AST مباشرة
pub struct SemanticAnalyzer {
    scopes: Vec<Scope>,
    diagnostics: crate::diagnostic_collector::DiagnosticCollector,
    current_function_return: Option<ShahinType>,
    in_loop: bool,
    in_async: bool,
    /// #172 (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01 / G5): true while the
    /// statement being analysed is a bare `ارجع` that is NOT the last statement
    /// of its block. The frozen G5 rule (tests/e3_g5) counts only an arm's
    /// TERMINAL value-return towards the result type — a return followed by
    /// sibling statements has unreachable trailing code and does not
    /// contribute. Legacy used to unify such a return into the function's
    /// inferred return type, so a legal program was rejected with
    /// «تضارب في الأنواع: عدد لا يتطابق مع نص». Only bare returns are
    /// suppressed; returns inside nested blocks/ifs establish their own
    /// terminality when that block is analysed.
    suppress_return_type_check: bool,
    /// #172: true while the enclosing function has NO declared return annotation
    /// (its `current_function_return` is a fresh inference variable). The G5
    /// terminal-return suppression above applies ONLY to this inferred axis:
    /// an explicitly annotated function must still reject a non-terminal
    /// `ارجع "نص";` in a `-> عدد` body, otherwise the repair would open a
    /// type-confusion hole instead of closing a false reject.
    current_return_is_inferred: bool,
    /// Nesting depth for explicit `unsafe { ... }` blocks. Raw-pointer
    /// dereferences are rejected unless this depth is nonzero.
    unsafe_depth: usize,
    arena: crate::semantic_arena::SemanticArena,
    // Store instantiated generic types for MIR generation (legacy String-based)
    instantiated_struct_types: HashMap<String, ShahinType>,
    // I11.0.5 Phase 4.4A.2: Canonical identity-based instantiated struct types
    instantiated_struct_types_by_id: HashMap<crate::symbol_identity::TypeId, ShahinType>,
    // Store function return types for MIR-to-IR conversion (legacy String-based)
    function_return_types: HashMap<String, ShahinType>,
    // I11.0.5 Phase 4.4A.2: Canonical identity-based function return types
    function_return_types_by_id: HashMap<crate::symbol_identity::FunctionId, ShahinType>,

    // ==================== Type Inference Engine ====================
    next_type_var: usize,
    type_subst: HashMap<usize, ShahinType>,
    /// Override types for variables (for type coercion like int -> &int) - legacy String-based
    var_type_overrides: HashMap<String, ShahinType>,
    /// I11.0.5 Phase 4.4A.2: Canonical identity-based type overrides
    var_type_overrides_by_id: HashMap<LocalId, ShahinType>,

    // ==================== نظام السمات (Traits) ====================
    /// جدول القيود البرمجية للأنواع العامة: TypeVar ID -> قائمة أسماء السمات (Bounds)
    pub type_bounds: HashMap<usize, Vec<String>>,
    /// I11.0.5 CRITICAL: Canonical trait bounds using TraitId instead of String (INV-MD36)
    pub canonical_type_bounds: HashMap<usize, Vec<crate::symbol_identity::TraitId>>,

    current_line: usize,
    /// Semantic analysis stack for cycle detection: (address as usize, description)
    analysis_stack: Vec<(usize, String)>,
    /// Recursion depth guard to prevent stack overflow
    recursion_guard: crate::recursion_guard::RecursionGuard,

    // ==================== نظام الوحدات (Module System) ====================
    /// رأس المكتبة القياسية (يُضاف للملفات المستوردة)
    stdlib_header: String,
    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: the prelude names this build does
    /// not implement, computed once from `stdlib_header` on first use. The
    /// authority is the prelude text plus `builtin_registry::is_builtin`, so the
    /// supported and unsupported halves cannot drift apart.
    stdlib_unsupported: Option<HashSet<String>>,
    /// تتبع الاستيرادات للدوائر
    import_stack: Vec<String>,
    /// D-5 / #85: the explicit import root — the directory of the file being
    /// compiled. `None` keeps the legacy CWD-first rules (library callers that
    /// never set it behave exactly as before).
    import_base: Option<std::path::PathBuf>,
    /// AO-SEMANTIC-FABRICATED-SPAN-01 (D-3): the injected source text registry.
    /// When present, AST `SourceSpan`s (byte offsets) resolve to real
    /// (line, column) for diagnostics. When absent — every library caller that
    /// never supplies text — diagnostics carry NO position, which is honest;
    /// fabricating `(current_line, 1)` at the display root was the defect
    /// (contract D-3 §4 forbids a invented location).
    span_source: Option<std::rc::Rc<crate::source_manager::SourceManager>>,
    /// تخزين برامج الملفات المستوردة لتوليد الكود
    pub imported_programs: Vec<crate::ast::Program>,
    /// تتبع الرموز العامة (العامة) للتحكم في الرؤية عند الاستيراد
    pub public_symbols: HashSet<String>,
    /// تجميع كل أسماء الدوال المكتشفة للتحقق من الملكية لاحقًا
    pub discovered_functions: Vec<String>,
    /// F1: C-bound extern declarations: Shahin name -> exact C symbol.
    pub c_extern_symbols: HashMap<String, String>,

    // ==================== نظام الـ Drop (Destructors) ====================
    // I11.0.5 Phase 4.4B.2.3: Removed custom_destructors - now stored in SemanticArena only
    /// اسم الدالة -> مجموعة قائمة الأنواع الملموسة (Concrete Types) المطلوبة للمونومورفيزم
    required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>,
    /// Hard, non-bypassable generic call soundness failures (including under --force).
    generic_soundness_failed: bool,

    // ==================== نظام الملكية والمراجع (Ownership) ====================
    ownership: OwnershipSystem,
    // Track LocalIds for variables (name -> LocalId), one map per function body
    // so a callee name never reuses the caller's binding.
    var_local_id_scopes: Vec<HashMap<String, LocalId>>,
    // Counter for generating new LocalIds
    next_local_id: usize,
    // Track reference targets: ref_var_name -> borrowed_var_name (legacy String-based)
    ref_targets: HashMap<String, String>,
    // I11.0.5 Phase 4.4A.2: Canonical identity-based reference targets
    ref_targets_by_id: HashMap<LocalId, LocalId>,
    // AO-LEGACY-REBORROW-FALSE-REJECT-01: the borrow id created by the most
    // recent `&...`/`&متحرك ...` expression, so the enclosing declaration can
    // bind it to the reference variable that holds it. The arena does this in
    // `ownership_context::bind_last_borrow_to_holder`; the legacy walk never
    // did, which left every legacy borrow unholdered and made `nll_end_for`
    // fall back to the borrowed variable's last use (the measured false
    // reject of a legal P6/T16 reborrow).
    last_reference_borrow: Option<usize>,

    // AO-LEGACY-MUT-BORROW-LIVENESS-01 (#104): while the target of a borrow
    // (`&س` / `&متحرك س`) is being analyzed, reading the place is not a use of
    // it — the borrow machinery (`OwnershipSystem::borrow`) owns that verdict.
    // Set around the target analysis in `analyze_reference_expression` so the
    // new read-while-mutably-borrowed check does not fire on the borrow itself.
    suppress_borrow_read_check: bool,

    // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: LocalIds bound to by-value function
    // parameters. A parameter is caller memory, so it is never consumed: reading
    // it (assignment, declaration-initializer, return) is a read, and the owning
    // destination gets its own duplicate.
    byval_param_local_ids: HashSet<LocalId>,

    // Track extern function names for special ownership handling
    extern_functions: HashSet<String>,

    // ==================== Runtime ABI Verification (P1) ====================
    runtime_abi_registry: Option<crate::runtime_abi::RuntimeAbiRegistry>,

    // ==================== نظام التقاط closures (Closure Capture) ====================
    /// عندما يكون Some، نمر بتحليل جسم closure،
    /// وهذه القائمة تجمع أسماء المتغيرات الخارجية المُستخدمة داخله
    closure_capture_active: Option<Vec<String>>,
    /// محلّل التقاط closures المتقدم — يعتمد على ClosureCaptureAnalyzer
    closure_capture_analyzer: Option<ClosureCaptureAnalyzer>,
    /// هل نحن بصدد تحليل move closure؟
    closure_is_move: bool,

    // ==================== Arena integration (kept for dual-path registration) ====================
    arena_for_analysis: Option<*mut crate::semantic_arena::SemanticArena>,
    pending_functions: Vec<PendingFunctionRegistration>,
    pending_struct_methods: HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>,
    pending_structs: Vec<(String, Vec<(String, ShahinType)>)>,
    pending_enums: Vec<(String, Vec<EnumVariantInfo>)>,
    pending_traits: Vec<(String, TraitInfo)>,
    pending_trait_impls: Vec<(
        String,
        String,
        HashMap<String, (Vec<ShahinType>, ShahinType)>,
    )>,
    pending_generic_functions: Vec<(String, Vec<GenericParamInfo>)>,
    pending_generic_structs: Vec<(String, Vec<GenericParamInfo>)>,
    pending_generic_enums: Vec<(String, Vec<GenericParamInfo>)>,
    /// Names of functions/externs pre-registered in global scope (Pass 0)
    /// so forward references (e.g., stdlib functions calling each other) resolve.
    /// Removed from the set once the real definition is analyzed in Phase 2.
    pre_registered_functions: std::collections::HashSet<String>,
}

/// معلومات السمة (Trait)
#[derive(Debug, Clone)]
pub struct TraitInfo {
    pub name: String, // For diagnostics and backward compatibility
    pub trait_id: Option<crate::symbol_identity::TraitId>, // Canonical trait identifier (I11.0.5 Phase 4.1)
    pub methods: Vec<TraitMethodInfo>,
    pub has_default_impl: bool,  // هل تحتوي على تطبيقات افتراضية؟
    pub bounds: Vec<TraitBound>, // Trait bounds مثل: T: محولات
    pub where_clause: Option<WhereClause>, // Where clause
    pub is_object_safe: bool,    // هل يمكن استخدام ككائن trait؟
    pub associated_types: Vec<AssociatedTypeInfo>, // الأنواع المرتبطة
}

/// معلومات النوع المرتبط (Associated Type)
#[derive(Debug, Clone)]
pub struct AssociatedTypeInfo {
    pub name: String,
    pub bounds: Vec<String>,                                  // قيود النوع
    pub default_type: Option<crate::type_id::CompilerTypeId>, // النوع الافتراضي (TypeId)
}

/// معلومات دالة السمة
#[derive(Debug, Clone)]
pub struct TraitMethodInfo {
    pub name: String,
    pub parameters: Vec<ShahinType>,
    pub return_type: ShahinType,
    pub has_default_impl: bool, // هل لها تطبيق افتراضي؟
}

impl SemanticAnalyzer {
    /// Access the transitional SemanticArena (if set) for function registration/lookup.
    fn with_arena_mut<F, T>(&mut self, f: F) -> Option<T>
    where
        F: FnOnce(&mut crate::semantic_arena::SemanticArena) -> T,
    {
        let arena = self.arena_for_analysis?;
        Some(f(unsafe { &mut *arena }))
    }

    fn with_arena<F, T>(&self, f: F) -> Option<T>
    where
        F: FnOnce(&crate::semantic_arena::SemanticArena) -> T,
    {
        let arena = self.arena_for_analysis?;
        Some(f(unsafe { &*arena }))
    }

    /// Check if a type is safe for cross-thread operations (Send)
    /// Returns Some(error_message) if not safe, None if safe
    pub fn check_thread_send_safe(&self, ty: &ShahinType, var_name: &str) -> Option<String> {
        if !ty.is_send_safe() {
            Some(format!(
                "Variable '{}' of type '{}' is not safe for cross-thread transfer (must be Send)",
                var_name, ty
            ))
        } else {
            None
        }
    }

    /// Check if a type is safe for sharing between threads (Sync)
    /// Returns Some(error_message) if not safe, None if safe
    pub fn check_thread_sync_safe(&self, ty: &ShahinType, var_name: &str) -> Option<String> {
        if !ty.is_sync_safe() {
            Some(format!(
                "Variable '{}' of type '{}' is not safe for sharing between threads (must be Sync)",
                var_name, ty
            ))
        } else {
            None
        }
    }

    /// Check if a type is managed by a memory region
    /// Returns true if the type is a Region type
    pub fn is_region_type(&self, ty: &ShahinType) -> bool {
        ty.is_region()
    }

    pub fn new() -> Self {
        let mut global_scope = Scope::new();

        // إضافة الدوال الرياضية القياسية
        let _ = global_scope.define(
            "جيب".to_string(),
            ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)),
        );
        let _ = global_scope.define(
            "جيب_تمام".to_string(),
            ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)),
        );
        let _ = global_scope.define(
            "ظل".to_string(),
            ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)),
        );
        let _ = global_scope.define(
            "جذر".to_string(),
            ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)),
        );
        let _ = global_scope.define(
            "أس".to_string(),
            ShahinType::Function(
                vec![ShahinType::Number, ShahinType::Number],
                Box::new(ShahinType::Float),
            ),
        );
        // ملاحظة: 'مطلق' محجوز حالياً كدالة مدمجة ولا يمكن استخدامه كمتغير
        // استخدم 'رياضيات_مطلق' من المكتبة القياسية بدلاً من ذلك
        // let _ = global_scope.define(
        //     "مطلق".to_string(),
        //     ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Number)),
        // );

        // دوال النصوص
        let _ = global_scope.define(
            "طول_النص".to_string(),
            ShahinType::Function(vec![ShahinType::Str], Box::new(ShahinType::Number)),
        );

        // دوال الطباعة والإدخال
        let _ = global_scope.define(
            "اطبع".to_string(),
            ShahinType::Function(vec![ShahinType::Unknown], Box::new(ShahinType::Void)),
        );
        let _ = global_scope.define(
            "ادخل".to_string(),
            ShahinType::Function(vec![ShahinType::Unknown], Box::new(ShahinType::Void)),
        );

        // دوال القوائم
        let _ = global_scope.define(
            "انشئ_قائمة".to_string(),
            ShahinType::Function(
                vec![],
                Box::new(ShahinType::Array(Box::new(ShahinType::Number), None)),
            ),
        );
        let _ = global_scope.define(
            "اضف".to_string(),
            ShahinType::Function(
                vec![
                    ShahinType::Array(Box::new(ShahinType::Unknown), None),
                    ShahinType::Unknown,
                ],
                Box::new(ShahinType::Void),
            ),
        );
        let _ = global_scope.define(
            "احذف".to_string(),
            ShahinType::Function(
                vec![
                    ShahinType::Array(Box::new(ShahinType::Unknown), None),
                    ShahinType::Number,
                ],
                Box::new(ShahinType::Void),
            ),
        );
        let _ = global_scope.define(
            "حجم".to_string(),
            ShahinType::Function(
                vec![ShahinType::Array(Box::new(ShahinType::Unknown), None)],
                Box::new(ShahinType::Number),
            ),
        );

        let mut result = Self {
            scopes: vec![global_scope],
            diagnostics: crate::diagnostic_collector::DiagnosticCollector::new(),
            current_function_return: None,
            in_loop: false,
            in_async: false,
            suppress_return_type_check: false,
            current_return_is_inferred: false,
            unsafe_depth: 0,
            arena_for_analysis: None,
            pending_functions: Vec::new(),
            pending_struct_methods: HashMap::new(),
            // Add these to facilitate type resolution
            pending_structs: Vec::new(),
            pending_enums: Vec::new(),
            // نظام السمات (pending buffers)
            pending_traits: Vec::new(),
            pending_trait_impls: Vec::new(),
            next_type_var: 0,
            type_subst: HashMap::new(),
            var_type_overrides: HashMap::new(),
            // I11.0.5 Phase 4.4A.2: Canonical identity-based type overrides
            var_type_overrides_by_id: HashMap::new(),
            // دعم الأنواع العامة (pending buffers)
            pending_generic_functions: Vec::new(),
            pending_generic_structs: Vec::new(),
            pending_generic_enums: Vec::new(),
            pre_registered_functions: std::collections::HashSet::new(),
            required_instantiations: HashMap::new(),
            generic_soundness_failed: false,
            type_bounds: HashMap::new(),
            canonical_type_bounds: HashMap::new(),
            // Store instantiated generic struct types for MIR generation (legacy String-based)
            instantiated_struct_types: HashMap::new(),
            // I11.0.5 Phase 4.4A.2: Canonical identity-based instantiated struct types
            instantiated_struct_types_by_id: HashMap::new(),
            // Store function return types for extern function handling (legacy String-based)
            function_return_types: HashMap::new(),
            // I11.0.5 Phase 4.4A.2: Canonical identity-based function return types
            function_return_types_by_id: HashMap::new(),
            current_line: 1,
            analysis_stack: Vec::new(),
            recursion_guard: crate::recursion_guard::RecursionGuard::new(200),
            // نظام الملكية والمراجع
            ownership: OwnershipSystem::new(),
            // Track LocalIds for variables
            var_local_id_scopes: vec![HashMap::new()],
            next_local_id: 0,
            // Track reference targets for dangling reference detection (legacy String-based)
            ref_targets: HashMap::new(),
            // I11.0.5 Phase 4.4A.2: Canonical identity-based reference targets
            ref_targets_by_id: HashMap::new(),
            last_reference_borrow: None,
            suppress_borrow_read_check: false,
            // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: by-value parameter LocalIds
            byval_param_local_ids: HashSet::new(),
            // Track extern function names
            extern_functions: HashSet::new(),
            // Runtime ABI verification registry
            runtime_abi_registry: Some(crate::runtime_abi::create_default_registry()),
            // نظام التقاط closures
            closure_capture_active: None,
            closure_capture_analyzer: None,
            closure_is_move: false,
            arena: crate::semantic_arena::SemanticArena::new(),
            // نظام الـ Drop (Destructors) - I11.0.5 Phase 4.4B.2.3: custom_destructors removed
            // نظام الوحدات
            stdlib_header: String::new(),
            stdlib_unsupported: None,
            import_stack: Vec::new(),
            import_base: None,
            span_source: None,
            imported_programs: Vec::new(),
            public_symbols: HashSet::new(),
            discovered_functions: Vec::new(),
            c_extern_symbols: HashMap::new(),
        };

        // Register ownership signatures for ALL built-in functions
        // FunctionOwnershipSignature is the single source of truth for borrow-vs-move decisions
        {
            for (name, params) in crate::semantic::builtins::builtin_ownership_signatures() {
                let mut sig = FunctionOwnershipSignature::new(name.to_string());
                for p in params {
                    sig.add_param(p);
                }
                result.ownership.register_function_signature(sig);
            }
        }

        // إضافة السمات القياسية (Std Traits)
        Self::register_std_traits(&mut result);

        // Pre-register self-hosted compiler structs so forward references resolve
        // (parser/type_parser.sha uses &محلل before parser/parser.sha defines the struct).
        // The token-stream arrays hold numeric token tags, values and span
        // coordinates. They were registered with an Unknown element, which the
        // raw-access guard then refused (`مصفوفة_احصل`/`مصفوفة_عين` on
        // `ت.الأنواع`); the element is known here, so it is declared as Number.
        let tiar_fields = vec![
            (
                "الانواع".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "القيم".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "نطاق_اسطر".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "نطاق_اعمده".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            ("الموقع".to_string(), ShahinType::Number),
        ];
        let _ = result.scopes[0].define(
            "تيار_مفردات".to_string(),
            ShahinType::Struct("تيار_مفردات".to_string(), tiar_fields.clone()),
        );
        result
            .pending_structs
            .push(("تيار_مفردات".to_string(), tiar_fields.clone()));

        // Same as the token stream: these arrays hold numbers (string indices,
        // line/column numbers, severity levels).
        let majmo3_fields = vec![
            (
                "الرموز".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "الرسائل".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "الاسطر".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "الاعمده".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            (
                "المستويات".to_string(),
                ShahinType::Array(Box::new(ShahinType::Number), None),
            ),
            ("العدد".to_string(), ShahinType::Number),
        ];
        let _ = result.scopes[0].define(
            "مجمع_تشخيصات".to_string(),
            ShahinType::Struct("مجمع_تشخيصات".to_string(), majmo3_fields.clone()),
        );
        result
            .pending_structs
            .push(("مجمع_تشخيصات".to_string(), majmo3_fields.clone()));

        let mohallil_fields = vec![
            (
                "التيار".to_string(),
                ShahinType::Ref(
                    Box::new(ShahinType::Struct(
                        "تيار_مفردات".to_string(),
                        tiar_fields.clone(),
                    )),
                    true,
                ),
            ),
            (
                "المشخصات".to_string(),
                ShahinType::Struct("مجمع_تشخيصات".to_string(), majmo3_fields.clone()),
            ),
            // These two hold whole AST nodes (`عقدة_تعبير` / `عقدة_جملة`), not
            // numbers. The array builtins (`مصفوفة_أضف` / `مصفوفة_احصل`) are
            // number-only today, so no element type can be written here: the
            // element stays Unknown and the raw-access guard keeps refusing
            // reads from these two stores. Recorded, not hidden.
            (
                "التعبيرات".to_string(),
                ShahinType::Array(Box::new(ShahinType::Unknown), None),
            ),
            (
                "البيانات".to_string(),
                ShahinType::Array(Box::new(ShahinType::Unknown), None),
            ),
            ("عدد_التعبيرات".to_string(), ShahinType::Number),
            ("عدد_البيانات".to_string(), ShahinType::Number),
        ];
        let mohallil_type = ShahinType::Struct("محلل".to_string(), mohallil_fields.clone());
        let _ = result.scopes[0].define("محلل".to_string(), mohallil_type);
        result
            .pending_structs
            .push(("محلل".to_string(), mohallil_fields));

        // Pre-register self-host helper functions (for forward references)
        // Only register if not already defined in the scope
        let helper_functions = vec![
            ("هل_لاحقه", vec![ShahinType::Number], ShahinType::Boolean),
            ("هل_حرف_رقم", vec![ShahinType::Number], ShahinType::Boolean),
            ("هل_حرف_نص", vec![ShahinType::Number], ShahinType::Boolean),
            (
                "هل_حرف_منطقي",
                vec![ShahinType::Number],
                ShahinType::Boolean,
            ),
            (
                "اولويه_المفرده",
                vec![ShahinType::Number],
                ShahinType::Number,
            ),
        ];
        for (name, params, ret) in helper_functions {
            if !result.scopes[0].contains(name) {
                let func_type = ShahinType::Function(params.clone(), Box::new(ret.clone()));
                let _ = result.scopes[0].define(name.to_string(), func_type.clone());
            }
        }

        result
    }

    /// إنشاء محلّل دلالي مع رأس المكتبة القياسية
    /// يُستخدم لدعم استيراد الملفات التي تعتمد على دوال المكتبة القياسية
    pub fn with_stdlib(stdlib_header: String) -> Self {
        let mut analyzer = Self::new();
        analyzer.stdlib_header = stdlib_header;
        analyzer
    }

    /// AO-SEMANTIC-FABRICATED-SPAN-01 (D-3) step 1: attach the source text
    /// registry so node spans can be resolved to real (line, column). Callers
    /// that own the exact text the parser was created with (the CLI legacy
    /// route, mirroring `CliSpanResolver` at `main.rs:1310`) supply it;
    /// everyone else keeps the honest no-position behaviour.
    pub fn with_span_source(
        mut self,
        span_source: std::rc::Rc<crate::source_manager::SourceManager>,
    ) -> Self {
        self.span_source = Some(span_source);
        self
    }

    /// Resolve an AST node's byte span to a real diagnostic `Span` (1-based
    /// line/column via `SourceManager` — the single byte→position authority).
    /// Returns `None` when no manager is injected or the span does not belong
    /// to a registered file; an absent position is honest, an invented one is
    /// the defect this closes.
    /// D-3 (M3): an `ast::Span` is displayable only when it names a 1-based
    /// source site. `(0,0)` is the bookkeeping sentinel (`Location::dummy`),
    /// never a position — a caller that has nothing better stays `None`.
    fn display_span(span: Span) -> Option<Span> {
        if span.start.line == 0 || span.start.column == 0 {
            None
        } else {
            Some(span)
        }
    }

    /// D-3 (M3): the source site an ownership error already carries.
    ///
    /// `OwnershipError` records the locations of the two facts involved; the
    /// diagnostic used to pass `None` at these call sites even though the
    /// error held a real span, so the CLI showed the message with no `-->`
    /// line. The span that names the *offending* site is used:
    /// the use for use-after-move, the new borrow for a conflict, the store
    /// for a drop-while-borrowed. `LifetimeMismatch` carries no span (it names
    /// two lifetimes, not a source site) and stays an honest absence.
    fn ownership_error_span(err: &crate::ownership::OwnershipError) -> Option<Span> {
        use crate::ownership::OwnershipError as E;
        let span = match err {
            E::UseAfterMove { use_location, .. } => *use_location,
            E::UseOfUndeclaredVariable { location, .. } => *location,
            E::BorrowConflict { second_borrow, .. } => *second_borrow,
            E::MutBorrowWhileSharedBorrow { new_borrow, .. } => *new_borrow,
            E::SharedBorrowWhileMutBorrow { new_borrow, .. } => *new_borrow,
            E::MoveFromMutableReference { location, .. } => *location,
            E::UseAfterPartialMove { use_location, .. } => *use_location,
            E::NullPointerDereference { location } => *location,
            E::UseAfterDrop { use_location, .. } => *use_location,
            E::DropWhileBorrowed { drop_location, .. } => *drop_location,
            E::DropWhileMoved { drop_location, .. } => *drop_location,
            E::UseAfterLifetime { use_location, .. } => *use_location,
            E::BorrowAfterLifetime {
                borrow_location, ..
            } => *borrow_location,
            E::DanglingReference {
                reference_location, ..
            } => *reference_location,
            E::ReturnReferenceToLocal { location, .. } => *location,
            E::MoveWhileBorrowed { move_location, .. } => *move_location,
            E::MutateWhileBorrowed {
                mutate_location, ..
            } => *mutate_location,
            E::UseWhileBorrowed { use_location, .. } => *use_location,
            E::BorrowMutOfImmutable { location, .. } => *location,
            E::LifetimeMismatch { .. } => return None,
        };
        Self::display_span(span)
    }

    pub fn span_of(&self, ss: &crate::source_manager::SourceSpan) -> Option<Span> {
        let sm = self.span_source.as_ref()?;
        if *ss == crate::source_manager::SourceSpan::UNKNOWN {
            // The sentinel must never reach display (source_manager.rs:88-94).
            return None;
        }
        let file = sm.get(ss.file)?;
        let start = file.line_col(ss.start)?;
        let end = file.line_col(ss.end).unwrap_or(start);
        Some(Span {
            start: Position {
                line: start.line as usize,
                column: start.column as usize,
            },
            end: Position {
                line: end.line as usize,
                column: end.column as usize,
            },
        })
    }

    /// Whether a generic call violated an explicit type/arity contract.
    /// The CLI treats this as a hard code-generation barrier even with --force.
    pub fn has_generic_soundness_errors(&self) -> bool {
        self.generic_soundness_failed
    }

    // إضافة السمات القياسية (Debug, Clone, Copy)
    fn register_std_traits(&mut self) {
        for meta in crate::semantic::builtins::std_trait_metadata() {
            let methods = meta
                .methods
                .iter()
                .map(|m| TraitMethodInfo {
                    name: m.name.to_string(),
                    parameters: vec![],
                    return_type: match m.return_type {
                        "void" => ShahinType::Void,
                        "string" => ShahinType::Str,
                        "unknown" => ShahinType::Unknown,
                        _ => ShahinType::Unknown,
                    },
                    has_default_impl: m.has_default_impl,
                })
                .collect();
            self.add_trait(
                meta.name.to_string(),
                TraitInfo {
                    name: meta.name.to_string(),
                    trait_id: None,
                    methods,
                    has_default_impl: meta.has_default_impl,
                    bounds: vec![],
                    where_clause: None,
                    is_object_safe: meta.is_object_safe,
                    associated_types: vec![],
                },
            );
        }

    }

    // --- Type Inference Engine Methods ---
    fn new_type_var(&mut self) -> ShahinType {
        let id = self.next_type_var;
        self.next_type_var += 1;
        ShahinType::TypeVar(id)
    }

    pub fn resolve_type(&mut self, ty: ShahinType) -> ShahinType {
        match ty {
            ShahinType::TypeVar(id) => {
                if let Some(resolved) = self.type_subst.get(&id).cloned() {
                    let fully_resolved = self.resolve_type(resolved);
                    self.type_subst.insert(id, fully_resolved.clone());
                    fully_resolved
                } else {
                    ShahinType::TypeVar(id)
                }
            }
            ShahinType::Array(inner, size) => {
                ShahinType::Array(Box::new(self.resolve_type(*inner)), size)
            }
            ShahinType::Pointer(inner) => ShahinType::Pointer(Box::new(self.resolve_type(*inner))),
            ShahinType::Optional(inner) => {
                ShahinType::Optional(Box::new(self.resolve_type(*inner)))
            }
            ShahinType::Ref(inner, mutable) => {
                ShahinType::Ref(Box::new(self.resolve_type(*inner)), mutable)
            }
            ShahinType::Function(params, ret) => {
                let r_params = params.into_iter().map(|p| self.resolve_type(p)).collect();
                let r_ret = Box::new(self.resolve_type(*ret));
                ShahinType::Function(r_params, r_ret)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let r_params = params.into_iter().map(|p| self.resolve_type(p)).collect();
                let r_ret = Box::new(self.resolve_type(*ret));
                ShahinType::UnsafeFunction(r_params, r_ret)
            }
            _ => ty,
        }
    }

    /// Application of substitutions for generics
    pub fn apply_subst(&self, ty: ShahinType, subst: &HashMap<usize, ShahinType>) -> ShahinType {
        crate::trait_checker::apply_subst(ty, subst)
    }

    /// Create a fresh version of a type by replacing all TypeVars with new ones
    pub fn freshen_type(&mut self, ty: ShahinType) -> ShahinType {
        let mut mapping = HashMap::new();
        self.freshen_type_internal(ty, &mut mapping)
    }

    fn freshen_type_internal(
        &mut self,
        ty: ShahinType,
        mapping: &mut HashMap<usize, ShahinType>,
    ) -> ShahinType {
        match ty {
            ShahinType::TypeVar(id) => {
                if let Some(new_ty) = mapping.get(&id) {
                    new_ty.clone()
                } else {
                    let new_var = self.new_type_var();
                    mapping.insert(id, new_var.clone());
                    new_var
                }
            }
            ShahinType::Function(params, ret) => {
                let fresh_params = params
                    .into_iter()
                    .map(|p| self.freshen_type_internal(p, mapping))
                    .collect();
                let fresh_ret = self.freshen_type_internal(*ret, mapping);
                ShahinType::Function(fresh_params, Box::new(fresh_ret))
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let fresh_params = params
                    .into_iter()
                    .map(|p| self.freshen_type_internal(p, mapping))
                    .collect();
                let fresh_ret = self.freshen_type_internal(*ret, mapping);
                ShahinType::UnsafeFunction(fresh_params, Box::new(fresh_ret))
            }
            ShahinType::Array(inner, size) => {
                ShahinType::Array(Box::new(self.freshen_type_internal(*inner, mapping)), size)
            }
            ShahinType::Pointer(inner) => {
                ShahinType::Pointer(Box::new(self.freshen_type_internal(*inner, mapping)))
            }
            ShahinType::Ref(inner, m) => {
                ShahinType::Ref(Box::new(self.freshen_type_internal(*inner, mapping)), m)
            }
            ShahinType::Optional(inner) => {
                ShahinType::Optional(Box::new(self.freshen_type_internal(*inner, mapping)))
            }
            ShahinType::Future(inner) => {
                ShahinType::Future(Box::new(self.freshen_type_internal(*inner, mapping)))
            }
            ShahinType::Generic(name, params) => {
                let fresh_params = params
                    .into_iter()
                    .map(|p| self.freshen_type_internal(p, mapping))
                    .collect();
                ShahinType::Generic(name, fresh_params)
            }
            ShahinType::Struct(name, fields) => {
                let fresh_fields = fields
                    .into_iter()
                    .map(|(n, t)| (n, self.freshen_type_internal(t, mapping)))
                    .collect();
                ShahinType::Struct(name, fresh_fields)
            }
            ShahinType::Enum(name, variants) => {
                let fresh_variants = variants
                    .into_iter()
                    .map(|v| EnumVariantInfo {
                        name: v.name,
                        fields: v
                            .fields
                            .into_iter()
                            .map(|(n, t)| (n, self.freshen_type_internal(t, mapping)))
                            .collect(),
                        discriminant: v.discriminant,
                    })
                    .collect();
                ShahinType::Enum(name, fresh_variants)
            }
            _ => ty,
        }
    }
    pub fn instantiate_generic_type(
        &mut self,
        base_name: &str,
        params: Vec<ShahinType>,
    ) -> ShahinType {
        let tp_info = if let Some(info) = self.get_generic_struct(base_name) {
            Some(info.to_vec())
        } else if let Some(info) = self.get_generic_enum(base_name) {
            Some(info.to_vec())
        } else {
            None
        };

        if let Some(tp_info) = tp_info {
            if tp_info.len() != params.len() {
                // error will be caught during unification if this is used there
                return ShahinType::Generic(base_name.to_string(), params);
            }

            let mut subst = HashMap::new();
            for (i, info) in tp_info.iter().enumerate() {
                {
                    let id = info.type_var;
                    let arg_type = params[i].clone();

                    // Check trait bounds
                    self.check_trait_bounds(&arg_type, &info.bounds, None);

                    subst.insert(id, arg_type);
                }
            }

            // Check if it's a struct
            if let Some(fields) = self.get_struct(base_name) {
                let instantiated_fields = fields
                    .into_iter()
                    .map(|(n, t)| (n, self.apply_subst(t, &subst)))
                    .collect();
                let instantiated_name = format!(
                    "{}<{}>",
                    base_name,
                    params
                        .iter()
                        .map(|p| p.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                return ShahinType::Struct(instantiated_name, instantiated_fields);
            }

            // Check if it's an enum
            if let Some(variants) = self.get_enum(base_name) {
                let instantiated_variants = variants
                    .into_iter()
                    .map(|v| EnumVariantInfo {
                        name: v.name,
                        fields: v
                            .fields
                            .into_iter()
                            .map(|(n, t)| (n, self.apply_subst(t, &subst)))
                            .collect(),
                        discriminant: v.discriminant,
                    })
                    .collect();
                let instantiated_name = format!(
                    "{}<{}>",
                    base_name,
                    params
                        .iter()
                        .map(|p| p.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                return ShahinType::Enum(instantiated_name, instantiated_variants);
            }
        }
        ShahinType::Generic(base_name.to_string(), params)
    }

    /// Check if a type satisfies a trait bound (محسّن)
    /// I11.0.5 Phase 4.4A.2: Use canonical_type_bounds when available
    pub fn type_implements_trait(&self, ty: &ShahinType, trait_name: &str) -> bool {
        let ty = match ty {
            ShahinType::TypeVar(id) => {
                if let Some(resolved) = self.type_subst.get(id) {
                    resolved.clone()
                } else {
                    // I11.0.5 Phase 4.4A.2: Check canonical bounds first (INV-MD36)
                    if let Some(arena) = self.arena_for_analysis {
                        let canonical_bounds = unsafe { (*arena).get_canonical_type_bounds() };
                        if let Some(bounds) = canonical_bounds.get(id) {
                            let trait_id = unsafe { (*arena).symbols.lookup_trait(trait_name) };
                            if let Some(trait_id) = trait_id {
                                return bounds.contains(&trait_id);
                            }
                        }
                    }
                    // Fallback to legacy bounds for tests without arena
                    if let Some(bounds) = self.type_bounds.get(id) {
                        return bounds.contains(&trait_name.to_string())
                            || bounds.iter().any(|b| {
                                Self::normalize_arabic_name(b)
                                    == Self::normalize_arabic_name(trait_name)
                            });
                    }
                    return true; // Assume true for unresolved TypeVars (checked later)
                }
            }
            _ => ty.clone(),
        };

        let normalized_trait = Self::normalize_arabic_name(trait_name);

        // Check standard traits (built-in)
        if self.check_standard_trait(&ty, &normalized_trait) {
            return true;
        }

        if let Some(name) = match ty {
            ShahinType::Struct(name, _) | ShahinType::Enum(name, _) => Some(name),
            _ => None,
        } {
            if self.has_trait_impl(&normalized_trait, &name) {
                return true;
            }
        }

        false
    }

    /// ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C), unified by WP-L1: this is the
    /// ONE Copy/Move predicate for value transfer, and it answers with the same
    /// rules the canonical carrier uses (`SemanticArena::type_properties_for_kind`):
    /// Copy iff the value is a true Copy scalar/builtin (`مؤشر` and an استعارة
    /// included, spec §3.6), or a struct that is BOTH structurally eligible (all
    /// fields Copy, spec §3.8) AND opted in by implementing `نسخ_مباشر` (spec
    /// §4.1), or an enum/Option whose payloads are all Copy (spec §3.9).
    ///
    /// Everything else is Move — `نص` above all (spec §3.3: a heap string is
    /// moved by assignment, never copied), plus `Unknown`/`TypeVar`, arrays,
    /// functions and a struct whose field list cannot be resolved.
    ///
    /// Before this package the transfer predicate opened with
    /// `ShahinType::is_primitive()`, which groups `نص` with the scalars, so the
    /// front end called a string assignment a Copy while the carrier recorded a
    /// Move: the same transfer had two authorities and the front-end `E30003`
    /// for it never existed — the gate alone reported it. One predicate, one
    /// answer; `is_copy_field_inner` is that predicate and is used verbatim.
    fn is_copy_for_move(&mut self, ty: &ShahinType) -> bool {
        let resolved = self.resolve_type(ty.clone());
        // The shared predicate is the only source of Copy/Move. Arena type
        // properties are derived from the same rules and are not read here.
        self.is_copy_field_inner(&resolved, 0)
    }

    /// ADR-OWNERSHIP-ARGUMENT-TRANSFER-01 (spec §4.2, §12): is this identifier a
    /// by-value parameter of the enclosing function?
    ///
    /// A call argument is caller memory: the ABI hands the callee a copy of the
    /// caller's representation, so the callee never consumes what it received.
    /// A transfer whose *source* is a parameter is therefore a read plus a
    /// duplicate into the destination — not a move of the parameter. Without this
    /// carve-out, `دالة foo(س: نص) { متغير ص = س; اطبع_نص(س) }` was a false
    /// `E30003`: the declaration path marked `س` moved and the second read
    /// reported use-after-move. The genuine `تحرير(س)` release stays rejected
    /// (`DBLFREE-RELEASE-U1`/`-R1`), and the gate already skips parameter-rooted
    /// places in the R2 state machine and the UAM scan (continuation 20).
    fn is_byval_param(&self, name: &str) -> bool {
        self.local_id_for(name)
            .map(|id| self.byval_param_local_ids.contains(&id))
            .unwrap_or(false)
    }

    /// THE Copy/Move predicate (spec §3.3/§3.6/§3.8/§3.9), used for struct-field
    /// eligibility and for top-level value transfer alike. `نص` is Move here and
    /// everywhere: it owns heap data (§3.3), while `ShahinType::is_primitive`
    /// groups it with the scalars only for legacy type-shape questions. A raw
    /// `مؤشر` IS Copy (§3.6: a non-owning address), so a struct may opt into
    /// `نسخ_مباشر` with pointer fields without claiming ownership of the pointee.
    fn is_copy_field_inner(&mut self, ty: &ShahinType, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        let resolved = self.resolve_type(ty.clone());
        match &resolved {
            ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Void
            | ShahinType::Ref(_, _)
            | ShahinType::Pointer(_) => true,
            ShahinType::Struct(name, fields) => {
                if !self.implements_copy_marker(name) {
                    return false;
                }
                let field_types: Vec<ShahinType> = if fields.is_empty() {
                    match self.get_struct(name) {
                        Some(declared) => declared.into_iter().map(|(_, ft)| ft).collect(),
                        None => return false,
                    }
                } else {
                    fields.iter().map(|(_, ft)| ft.clone()).collect()
                };
                field_types
                    .iter()
                    .all(|ft| self.is_copy_field_inner(ft, depth + 1))
            }
            ShahinType::Optional(inner) => self.is_copy_field_inner(inner, depth + 1),
            ShahinType::Enum(name, variants) => {
                let payload_types: Vec<ShahinType> = if variants.is_empty() {
                    match self.get_enum(name) {
                        Some(declared) => declared
                            .into_iter()
                            .flat_map(|variant| variant.fields.into_iter().map(|(_, ty)| ty))
                            .collect(),
                        None => return false,
                    }
                } else {
                    variants
                        .iter()
                        .flat_map(|variant| variant.fields.iter().map(|(_, ty)| ty.clone()))
                        .collect()
                };
                payload_types
                    .iter()
                    .all(|ty| self.is_copy_field_inner(ty, depth + 1))
            }
            ShahinType::Str => false,
            // P2/S1: a built-in collection derives Copy from its element/key/
            // value types. Copy iff every parameter is concrete and Copy;
            // Unknown/TypeVar stay fail-closed (Move), and non-collection
            // generics keep the conservative non-Copy answer.
            ShahinType::Generic(name, params) => {
                ShahinType::is_builtin_collection_type(name, params.len())
                    && params.iter().all(|param| {
                        let param = self.resolve_type(param.clone());
                        !matches!(param, ShahinType::Unknown | ShahinType::TypeVar(_))
                            && self.is_copy_field_inner(&param, depth + 1)
                    })
            }
            _ => false,
        }
    }

    /// Does `struct_name` implement the opt-in Copy marker `نسخ_مباشر`?
    /// In the arena-backed path this is the arena's marker registry (which
    /// records method-less impls); otherwise the pending impl list is used.
    fn implements_copy_marker(&self, struct_name: &str) -> bool {
        let normalized = Self::normalize_arabic_name(struct_name);
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).struct_has_copy_marker(&normalized) }
        } else {
            self.pending_trait_impls.iter().any(|(t, s, _)| {
                Self::normalize_arabic_name(t) == "نسخ_مباشر"
                    && Self::normalize_arabic_name(s) == normalized
            })
        }
    }

    /// Check standard (built-in) traits
    fn check_standard_trait(&self, ty: &ShahinType, trait_name: &str) -> bool {
        let type_name = match ty {
            ShahinType::Number => "عدد",
            ShahinType::Int32 => "صحيح32",
            ShahinType::Int64 => "صحيح64",
            ShahinType::Float => "عشري",
            ShahinType::Float32 => "عشري32",
            ShahinType::Float64 => "عشري64",
            ShahinType::Boolean => "منطق",
            ShahinType::Char => "حرف",
            ShahinType::Byte => "بايت",
            ShahinType::Str => "نص",
            ShahinType::Void => "فارغ",
            ShahinType::Struct(name, _) => {
                return crate::trait_checker::check_standard_trait(name, trait_name)
            }
            ShahinType::Enum(name, _) => {
                return crate::trait_checker::check_standard_trait(name, trait_name)
            }
            _ => return false,
        };
        crate::trait_checker::check_standard_trait(type_name, trait_name)
    }

    /// Recursively check that a type satisfies all super trait requirements of a trait.
    /// I11.0.5 Phase 4.4B.2.1: Updated to use SymbolTraitInfoRegistry only.
    fn check_super_traits_recursive(
        &self,
        ty: &ShahinType,
        trait_name: &str,
        visited: &mut std::collections::HashSet<String>,
    ) -> bool {
        let normalized = Self::normalize_arabic_name(trait_name);
        if !visited.insert(normalized.clone()) {
            return true;
        }

        // Use canonical path only
        let canonical_result = self
            .with_arena(|arena| {
                if arena.get_symbol_trait_info_registry().is_empty() {
                    return None;
                }
                let symbol_table = &arena.symbols;
                let trait_id = symbol_table.lookup_trait_by_name(trait_name)?;
                let trait_registry = arena.get_symbol_trait_info_registry();
                let trait_info = trait_registry.get(&trait_id)?;
                Some(trait_info.clone())
            })
            .flatten();

        let trait_info = match canonical_result {
            Some(info) => info,
            None => return true,
        };

        for bound in &trait_info.bounds {
            let bound_normalized = Self::normalize_arabic_name(&bound.trait_name);
            if !self.type_implements_trait(ty, &bound_normalized) {
                return false;
            }
            if !self.check_super_traits_recursive(ty, &bound.trait_name, visited) {
                return false;
            }
        }
        true
    }

    /// Check if a type satisfies a set of trait bounds and add error if not
    pub fn check_trait_bounds(
        &mut self,
        ty: &ShahinType,
        bounds: &[String],
        span: Option<Span>,
    ) -> bool {
        for bound in bounds {
            if !self.type_implements_trait(ty, bound) {
                self.add_error(
                    format!("النوع '{}' لا يطبق السمة '{}' المطلوبة", ty, bound),
                    span,
                    SemanticErrorType::TypeMismatch,
                );
                return false;
            }
            let mut visited = std::collections::HashSet::new();
            if !self.check_super_traits_recursive(ty, bound, &mut visited) {
                self.add_error(
                    format!(
                        "النوع '{}' لا يطبق جميع متطلبات السمات الأم للسمة '{}'",
                        ty, bound
                    ),
                    span,
                    SemanticErrorType::TypeMismatch,
                );
                return false;
            }
        }
        true
    }

    fn unify(&mut self, t1: ShahinType, t2: ShahinType, span: Option<Span>) -> bool {
        let t1 = self.resolve_type(t1);
        let t2 = self.resolve_type(t2);

        if t1 == t2 {
            return true;
        }

        match (t1.clone(), t2.clone()) {
            (ShahinType::TypeVar(id), other) | (other, ShahinType::TypeVar(id)) => {
                // Occurs check: prevent infinite recursion (e.g., T = List<T>)
                if self.occurs_in(&id, &other) {
                    self.add_error(
                        "تضارب في الأنواع: نوع عام يحتوي على نفسه (occurs check)".to_string(),
                        span,
                        SemanticErrorType::TypeMismatch,
                    );
                    return false;
                }
                self.type_subst.insert(id, other);
                true
            }
            (ShahinType::Array(i1, _), ShahinType::Array(i2, _)) => self.unify(*i1, *i2, span),
            (ShahinType::Pointer(i1), ShahinType::Pointer(i2)) => {
                // Bare `مؤشر` is `Pointer(Byte)`: an opaque raw address that is
                // compatible with a typed `مؤشر<T>`, while `نص` (Str) stays a
                // distinct type and is never accepted as a pointer.
                if matches!(*i1, ShahinType::Byte) || matches!(*i2, ShahinType::Byte) {
                    true
                } else {
                    self.unify(*i1, *i2, span)
                }
            }
            // A raw pointer field may hold the address of a borrowed place:
            // `ح.ع = &ق` stores a reference into a `مؤشر<عدد>` field. Treat a
            // reference as assignable to a pointer of the same (or byte) pointee.
            (ShahinType::Pointer(i1), ShahinType::Ref(i2, _)) => {
                if matches!(*i1, ShahinType::Byte) {
                    true
                } else {
                    self.unify(*i1, *i2, span)
                }
            }
            (ShahinType::Ref(i1, _), ShahinType::Pointer(i2)) => {
                if matches!(*i2, ShahinType::Byte) {
                    true
                } else {
                    self.unify(*i1, *i2, span)
                }
            }
            (ShahinType::Optional(i1), ShahinType::Optional(i2)) => self.unify(*i1, *i2, span),
            (ShahinType::Ref(i1, m1), ShahinType::Ref(i2, m2)) => {
                // Mutable and immutable references are distinct types here. A
                // `&mut T` may be reborrowed as `&T` only at an explicit
                // reference-coercion site (see `coerce_mut_ref_argument`), not
                // implicitly wherever unification runs.
                if m1 != m2 {
                    return false;
                }
                self.unify(*i1, *i2, span)
            }
            (ShahinType::Generic(n1, p1), ShahinType::Generic(n2, p2)) => {
                if n1 != n2 || p1.len() != p2.len() {
                    return false;
                }
                for (a, b) in p1.into_iter().zip(p2.into_iter()) {
                    if !self.unify(a, b, span.clone()) {
                        return false;
                    }
                }
                true
            }
            (ShahinType::Struct(n1, f1), ShahinType::Struct(n2, f2)) => {
                // Extract base names (without type parameters) for comparison
                let base1 = n1.split('<').next().unwrap_or(&*n1).trim();
                let base2 = n2.split('<').next().unwrap_or(&*n2).trim();

                // Unify struct types by base name and their field types
                if base1 != base2 {
                    return false;
                }
                // Unify each field type
                for ((_, t1), (_, t2)) in f1.iter().zip(f2.iter()) {
                    if !self.unify(t1.clone(), t2.clone(), span.clone()) {
                        return false;
                    }
                }
                true
            }
            (ShahinType::Function(p1, r1), ShahinType::Function(p2, r2)) => {
                if p1.len() != p2.len() {
                    return false;
                }
                for (a, b) in p1.into_iter().zip(p2.into_iter()) {
                    if !self.unify(a, b, span.clone()) {
                        return false;
                    }
                }
                self.unify(*r1, *r2, span)
            }
            (ShahinType::UnsafeFunction(p1, r1), ShahinType::UnsafeFunction(p2, r2)) => {
                if p1.len() != p2.len() {
                    return false;
                }
                p1.iter()
                    .zip(p2.iter())
                    .all(|(a, b)| self.unify(a.clone(), b.clone(), span))
                    && self.unify(*r1, *r2, span)
            }
            (ShahinType::Unknown, _) | (_, ShahinType::Unknown) => true,
            // Numeric type coercions: allow implicit conversion between numeric types
            // Number/Int64 can be coerced to Byte, Char, Int32
            (ShahinType::Number, ShahinType::Byte)
            | (ShahinType::Byte, ShahinType::Number)
            | (ShahinType::Int64, ShahinType::Byte)
            | (ShahinType::Byte, ShahinType::Int64)
            | (ShahinType::Number, ShahinType::Char)
            | (ShahinType::Char, ShahinType::Number)
            | (ShahinType::Int64, ShahinType::Char)
            | (ShahinType::Char, ShahinType::Int64)
            | (ShahinType::Number, ShahinType::Int32)
            | (ShahinType::Int32, ShahinType::Number)
            | (ShahinType::Int64, ShahinType::Int32)
            | (ShahinType::Int32, ShahinType::Int64)
            | (ShahinType::Number, ShahinType::Float)
            | (ShahinType::Float, ShahinType::Number)
            | (ShahinType::Int64, ShahinType::Float)
            | (ShahinType::Float, ShahinType::Int64)
            | (ShahinType::Int32, ShahinType::Float)
            | (ShahinType::Float, ShahinType::Int32)
            | (ShahinType::Float32, ShahinType::Float64)
            | (ShahinType::Float64, ShahinType::Float32)
            // #172 (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01 / G4): the float
            // triangle was incomplete — `عشري` (Float) ↔ `عشري64` (Float64) and
            // `عشري32` (Float32) ↔ `عشري64` existed, but `عشري32 = 2.5` (a Float
            // literal against a Float32 annotation) was rejected with
            // «تضارب في الأنواع: عدد عشري32 لا يتطابق مع عدد عشري».
            | (ShahinType::Float, ShahinType::Float32)
            | (ShahinType::Float32, ShahinType::Float)
            // #172: `عشري64 = 4.25` (Float literal vs Float64 annotation) was
            // the remaining hole in the same triangle.
            | (ShahinType::Float, ShahinType::Float64)
            | (ShahinType::Float64, ShahinType::Float)
            // #172 (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01 / G4): the canonical
            // alias table (docs §9/§10, tests/e3_g4) maps `عدد64` to Number on the
            // arena route, but legacy maps it to Int64 (`string_to_type`) and the
            // coercion list above omitted the Number↔Int64 pair, so `متغير س:
            // عدد64 = 99` was rejected with the self-contradictory message
            // «تضارب في الأنواع: عدد لا يتطابق مع عدد». Both denote the same
            // canonical kind, so they coerce like every other numeric pair here.
            | (ShahinType::Number, ShahinType::Int64)
            | (ShahinType::Int64, ShahinType::Number) => true,
            // Auto-ref: allow T to match Ref(T, _) — auto-borrow
            (ShahinType::Ref(ref_ty, _), other) => {
                if *ref_ty == other {
                    true
                } else {
                    self.add_error(
                        format!("تضارب في الأنواع: {} لا يتطابق مع {}", t1, t2),
                        span,
                        SemanticErrorType::TypeMismatch,
                    );
                    false
                }
            }
            _ => {
                self.add_error(
                    format!("تضارب في الأنواع: {} لا يتطابق مع {}", t1, t2),
                    span,
                    SemanticErrorType::TypeMismatch,
                );
                false
            }
        }
    }
    // -------------------------------------

    /// Check if a type variable appears in a type (for occurs check)
    fn occurs_in(&self, type_var_id: &usize, target_type: &ShahinType) -> bool {
        match target_type {
            ShahinType::TypeVar(id) => *id == *type_var_id,
            ShahinType::Array(inner, _) => self.occurs_in(type_var_id, inner),
            ShahinType::Pointer(inner) => self.occurs_in(type_var_id, inner),
            ShahinType::Optional(inner) => self.occurs_in(type_var_id, inner),
            ShahinType::Ref(inner, _) => self.occurs_in(type_var_id, inner),
            ShahinType::Function(params, ret) => {
                params.iter().any(|p| self.occurs_in(type_var_id, p))
                    || self.occurs_in(type_var_id, ret)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                params.iter().any(|p| self.occurs_in(type_var_id, p))
                    || self.occurs_in(type_var_id, ret)
            }
            ShahinType::Struct(_, fields) => {
                fields.iter().any(|(_, ft)| self.occurs_in(type_var_id, ft))
            }
            ShahinType::Enum(_, _) => false,
            ShahinType::Generic(_, type_params) => {
                type_params.iter().any(|tp| self.occurs_in(type_var_id, tp))
            }
            _ => false,
        }
    }

    // Normalize Arabic type names for consistent comparison
    // This handles common variations like ه (Heh) vs ة (Tah Marbuta)
    fn normalize_arabic_name(name: &str) -> String {
        crate::trait_checker::normalize_arabic_name(name)
    }

    /// Parse a const size expression from the raw params string of `مصفوفة<T, N>`.
    /// Supports integer literals: `4`, `8`, `16`, etc.
    fn parse_const_size_from_params(params_str: &str) -> Option<ConstExpr> {
        // Split by comma at depth 0
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut depth = 0;
        for c in params_str.chars() {
            match c {
                '<' => {
                    depth += 1;
                    current.push(c);
                }
                '>' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => {
                    parts.push(current.trim().to_string());
                    current = String::new();
                }
                _ => current.push(c),
            }
        }
        if !current.trim().is_empty() {
            parts.push(current.trim().to_string());
        }
        // Second part (index 1) is the const size, if present
        if parts.len() < 2 {
            return None;
        }
        let raw = parts[1].trim();
        // Try parsing as integer literal
        if let Ok(n) = raw.parse::<u64>() {
            return Some(ConstExpr::Literal(ConstValue::Int(n)));
        }
        // If it's an identifier, treat as const param name
        if raw.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Some(ConstExpr::Name(raw.to_string()));
        }
        None
    }

    pub fn string_to_type(&self, name: &str) -> ShahinType {
        let name = name.trim();
        if name.is_empty() {
            return ShahinType::Unknown;
        }

        // Normalize for lookup
        let normalized = Self::normalize_arabic_name(name);
        if name.is_empty() {
            return ShahinType::Unknown;
        }
        // Check for reference types: &Type or &mut Type
        if name.starts_with("&") {
            let rest = name[1..].trim();
            let (inner_name, is_mutable) = if rest.starts_with("mut ") {
                (rest[4..].trim(), true)
            } else if rest.starts_with("متحرك ") {
                // AO-REF-MUT-PREFIX-SLICE-01: `"متحرك ".len()` is 11 BYTES
                // (م=2، ت=2، ح=2، ر=2، ك=2، مسافة=1)، وليس 10. قصّ 10 بايتات
                // كان يفصل بين الـ"م" والـ"ك" ويترك مسافة زائدة، فكان
                // `string_to_type(" عدد")` يعيد Unknown، و`&متحرك عدد` كان
                // يُصنّف مرجعاً مشتركاً (is_mutable=false) — وكل كتابة عبره
                // تُرفض خطأً. (مقيس 2026-11-06 على
                // `.temp/dbg_mut.sha` بالمسار القديم.)
                (rest["متحرك ".len()..].trim(), true)
            } else if rest.starts_with("متحرك") {
                (rest["متحرك".len()..].trim(), true)
            } else {
                (rest, false)
            };

            let inner_type = Box::new(self.string_to_type(inner_name));
            return ShahinType::Ref(inner_type, is_mutable);
        }

        // Check for generic parameters: Type<T, U>
        if let Some(start_idx) = name.find('<') {
            if let Some(end_idx) = name.rfind('>') {
                let base_name = normalized[..start_idx].trim();
                let params_str = &name[start_idx + 1..end_idx];

                // Split params by comma, but be careful with nested generics
                let mut params = Vec::new();
                let mut current_param = String::new();
                let mut depth = 0;

                for c in params_str.chars() {
                    match c {
                        '<' => {
                            depth += 1;
                            current_param.push(c);
                        }
                        '>' => {
                            depth -= 1;
                            current_param.push(c);
                        }
                        ',' if depth == 0 => {
                            params.push(self.string_to_type(current_param.trim()));
                            current_param = String::new();
                        }
                        _ => current_param.push(c),
                    }
                }
                if !current_param.trim().is_empty() {
                    params.push(self.string_to_type(current_param.trim()));
                }

                return match base_name {
                    "مصفوفة" | "array" | "Array" => {
                        if !params.is_empty() {
                            let element_type = params[0].clone();
                            // Check for a second param (const size) by re-parsing the raw params
                            let size = Self::parse_const_size_from_params(params_str);
                            ShahinType::Array(Box::new(element_type), size)
                        } else {
                            ShahinType::Array(Box::new(ShahinType::Unknown), None)
                        }
                    }
                    "اختياري" | "option" | "Optional" => {
                        if !params.is_empty() {
                            ShahinType::Optional(Box::new(params[0].clone()))
                        } else {
                            ShahinType::Optional(Box::new(ShahinType::Unknown))
                        }
                    }
                    // AO-LEGACY-OPTION-ANNOT-ALIAS-01: `خيار<T>` is the Option
                    // annotation spelling the builtin family already accepts
                    // (`is_builtin_option_name`, the parser's `enum_name:"خيار"`),
                    // but it had no type-table entry, so an annotation resolved to
                    // `Generic("خيار", [T])` and never unified with the
                    // `Optional(T)` that `بعض(...)` produces (measured: g8_8/g8_9,
                    // "خيار<عدد> لا يتطابق مع اختياري[عدد]"). The fold is applied
                    // ONLY when no declaration of that name exists: `src/stdlib/
                    // خيارات.sha` declares `هيكل خيار<T>`, and an imported program
                    // must keep the struct rule — the `_` arm below performs the
                    // registered-generic lookup in that case.
                    "خيار"
                        if self.get_generic_struct(base_name).is_none()
                            && self.get_generic_enum(base_name).is_none() =>
                    {
                        if !params.is_empty() {
                            ShahinType::Optional(Box::new(params[0].clone()))
                        } else {
                            ShahinType::Optional(Box::new(ShahinType::Unknown))
                        }
                    }
                    "مؤشر" | "pointer" | "Pointer" => {
                        if !params.is_empty() {
                            ShahinType::Pointer(Box::new(params[0].clone()))
                        } else {
                            // Bare `مؤشر` is `Pointer(Byte)`, matching the arena
                            // route's canonical identity. `Pointer(Unknown)`
                            // unified with every type, so legacy accepted a raw
                            // pointer stored in `نص` or a C extern `نص` result
                            // stored in `مؤشر` while arena rejected both.
                            ShahinType::Pointer(Box::new(ShahinType::Byte))
                        }
                    }
                    "منطقة" | "region" | "Region" => {
                        if !params.is_empty() {
                            ShahinType::Region(Box::new(params[0].clone()))
                        } else {
                            ShahinType::Region(Box::new(ShahinType::Unknown))
                        }
                    }
                    "مستقبل" | "future" | "Future" => {
                        if !params.is_empty() {
                            ShahinType::Future(Box::new(params[0].clone()))
                        } else {
                            ShahinType::Future(Box::new(ShahinType::Unknown))
                        }
                    }
                    _ => {
                        // Check if it's a known enum or struct with type parameters
                        let normalized = Self::normalize_arabic_name(base_name);

                        // Check if the base type is a generic enum definition
                        // Try both normalized and original name
                        let type_params = self
                            .get_generic_enum(&normalized)
                            .or_else(|| self.get_generic_enum(base_name));

                        if let Some(_type_params) = type_params {
                            // This is a generic type being instantiated
                            // e.g., نقطه<عدد> where نقطه has type parameter T
                            // We need to substitute the type parameters

                            // Create a new enum type with substituted type parameters
                            if let Some(variants) = self.get_enum(&normalized) {
                                // Clone the variants and substitute type variables
                                let mut substituted_variants: Vec<EnumVariantInfo> = Vec::new();
                                for variant in variants {
                                    let mut new_fields: Vec<(Option<String>, ShahinType)> =
                                        Vec::new();
                                    for (field_name, field_type) in &variant.fields {
                                        // For now, just use the type as-is
                                        // A full implementation would substitute type variables
                                        new_fields.push((field_name.clone(), field_type.clone()));
                                    }
                                    substituted_variants.push(EnumVariantInfo {
                                        name: variant.name.clone(),
                                        fields: new_fields,
                                        discriminant: variant.discriminant,
                                    });
                                }
                                return ShahinType::Enum(normalized, substituted_variants);
                            }
                        }

                        // Also check generic structs
                        if let Some(type_param_info) = self.get_generic_struct(&normalized) {
                            // This is a generic struct being used
                            if let Some(fields) = self.get_struct(&normalized) {
                                // Create substitution mapping: struct's type var ID -> provided type
                                // The key insight: we need to use the type param's TYPE VAR ID from the struct definition
                                // not from the provided params (which may be Unknown if type param is out of scope)
                                let mut subst: HashMap<usize, ShahinType> = HashMap::new();

                                // Get the struct's type parameters and map them to the provided params
                                for (i, param_info) in type_param_info.iter().enumerate() {
                                    if i < params.len() {
                                        // Get the type var ID from the struct's param
                                        {
                                            let struct_tp_id = param_info.type_var;

                                            // The provided param might be Unknown if type param is out of scope
                                            // So we need to look it up from the param_info directly
                                            // Actually, let's use the param name and look it up
                                            let _param_name = &param_info.name;

                                            // Try to resolve the provided type param from scope or use the param itself
                                            let provided_type = &params[i];

                                            // If the provided type is Unknown, use the struct's type var directly
                                            // Otherwise use the provided type
                                            match provided_type {
                                                ShahinType::Unknown => {
                                                    // Use the struct's type var - this shouldn't happen normally
                                                    // but let's handle it gracefully
                                                    subst.insert(
                                                        struct_tp_id,
                                                        ShahinType::TypeVar(param_info.type_var),
                                                    );
                                                }
                                                _ => {
                                                    subst.insert(
                                                        struct_tp_id,
                                                        provided_type.clone(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }

                                // Substitute type variables in fields
                                let instantiated_fields: Vec<(String, ShahinType)> = fields
                                    .iter()
                                    .map(|(n, t)| (n.clone(), self.apply_subst(t.clone(), &subst)))
                                    .collect();

                                // Create a unique name based on the actual type parameters
                                // This helps code generation find the correct struct definition
                                let type_params_str = params
                                    .iter()
                                    .map(|p| p.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                let struct_name = if type_params_str.is_empty() {
                                    normalized.clone()
                                } else {
                                    format!("{}<{}>", normalized, type_params_str)
                                };

                                return ShahinType::Struct(struct_name, instantiated_fields);
                            }
                        }

                        // Unknown generic type - create as generic
                        ShahinType::Generic(base_name.to_string(), params)
                    }
                };
            }
        }

        // Check user-defined structs/enums FIRST to allow names that normalize to built-in keywords
        if let Some(fields) = self.get_struct(&normalized) {
            return ShahinType::Struct(normalized, fields);
        }
        if let Some(variants) = self.get_enum(&normalized) {
            return ShahinType::Enum(normalized, variants);
        }

        match &*normalized {
            "عدد" | "رقم" | "int" => ShahinType::Number,
            "عدد32" | "int32" | "i32" => ShahinType::Int32,
            "عدد64" | "int64" | "i64" => ShahinType::Int64,
            "عشري" | "عائم" | "float" => ShahinType::Float,
            "عشري32" | "float32" | "f32" => ShahinType::Float32,
            "عشري64" | "float64" | "f64" => ShahinType::Float64,
            "منطقي" | "بوليان" | "bool" => ShahinType::Boolean,
            "حرف" | "char" | "Character" => ShahinType::Char,
            "بايت" | "byte" | "u8" => ShahinType::Byte,
            "نص" | "string" => ShahinType::Str,
            "فارغ" | "فراغ" | "void" => ShahinType::Void,
            "اختياري" | "option" | "Optional" => {
                ShahinType::Optional(Box::new(ShahinType::Unknown))
            }
            "مؤشر" | "pointer" | "Pointer" => {
                // Canonical raw pointer identity, shared with the arena route.
                ShahinType::Pointer(Box::new(ShahinType::Byte))
            }
            "مصفوفة" | "array" | "Array" => {
                ShahinType::Array(Box::new(ShahinType::Unknown), None)
            }
            "مستقبل" | "future" | "Future" => {
                ShahinType::Future(Box::new(ShahinType::Unknown))
            }
            // Thread Safety marker types
            "~ Send" | "~send" | "Send" => ShahinType::Send,
            "~ Sync" | "~sync" | "Sync" => ShahinType::Sync,
            // Region types
            "منطقة" | "region" | "Region" => ShahinType::Region(Box::new(ShahinType::Unknown)),
            _ => {
                if let Some(ty) = self.scopes.last().and_then(|s| s.get(&normalized)) {
                    ty
                } else {
                    ShahinType::Unknown
                }
            }
        }
    }

    pub fn diagnostics(&self) -> &crate::diagnostic_collector::DiagnosticCollector {
        &self.diagnostics
    }

    pub fn diagnostics_mut(&mut self) -> &mut crate::diagnostic_collector::DiagnosticCollector {
        &mut self.diagnostics
    }

    // Legacy method for backward compatibility during transition
    pub fn errors(&self) -> Vec<String> {
        self.diagnostics
            .diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect()
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics.has_errors()
    }

    /// Transfer all collected diagnostics into the session
    pub fn flush_to_session(&mut self, session: &mut crate::compiler_session::CompilerSession) {
        session.diagnostics.extend(&mut self.diagnostics);
    }

    fn add_error(&mut self, message: String, span: Option<Span>, error_type: SemanticErrorType) {
        use crate::diagnostic::DiagnosticBuilder;

        // AO-SEMANTIC-FABRICATED-SPAN-01 (D-3 steps 2-3): the old root turned an
        // absent position into `Span::new(self.current_line, 1)` — the exact
        // invented location contract D-3 §4 forbids, and doubly false because
        // `current_line` only advances in the top-level declaration loops.
        // An absent position now stays absent (the renderer handles
        // `primary_span: None`, `diagnostic_renderer.rs:137`); real positions
        // arrive via `span_of(&node.span)` from callers that hold the node.
        let error_code = match error_type {
            SemanticErrorType::UndefinedVariable => error_codes::SEM_UNDEFINED_VARIABLE,
            SemanticErrorType::AlreadyDefined => error_codes::SEM_ALREADY_DEFINED,
            SemanticErrorType::TypeMismatch => error_codes::SEM_TYPE_MISMATCH,
            SemanticErrorType::InvalidOperation => error_codes::SEM_INVALID_OPERATION,
            SemanticErrorType::InvalidArgument => error_codes::SEM_INVALID_ARGUMENT,
            SemanticErrorType::ReturnOutsideFunction => error_codes::SEM_RETURN_OUTSIDE_FUNCTION,
            SemanticErrorType::InvalidBreak => error_codes::SEM_INVALID_BREAK,
            SemanticErrorType::InvalidContinue => error_codes::SEM_INVALID_CONTINUE,
            SemanticErrorType::MissingReturnValue => error_codes::SEM_MISSING_RETURN_VALUE,
            SemanticErrorType::InvalidFunctionCall => error_codes::SEM_INVALID_FUNCTION_CALL,
            SemanticErrorType::InvalidSwitch => error_codes::SEM_INVALID_SWITCH,
            SemanticErrorType::DuplicateCase => error_codes::SEM_DUPLICATE_CASE,
            SemanticErrorType::DuplicateImpl => error_codes::SEM_DUPLICATE_IMPL,
            SemanticErrorType::CannotDereference => error_codes::OWN_CANNOT_DEREFERENCE,
            SemanticErrorType::InvalidTypeCast => error_codes::OWN_INVALID_TYPE_CAST,
            SemanticErrorType::OptionalUnwrapRequired => error_codes::OWN_OPTIONAL_UNWRAP_REQUIRED,
            SemanticErrorType::InvalidIndex => error_codes::OWN_INVALID_INDEX,
            SemanticErrorType::IndexOutOfBounds => error_codes::OWN_INDEX_OUT_OF_BOUNDS,
            SemanticErrorType::DivisionByZero => error_codes::OWN_DIVISION_BY_ZERO,
            SemanticErrorType::OwnershipError => error_codes::OWN_USE_AFTER_MOVE,
            SemanticErrorType::OwnershipSignatureMissing => error_codes::OWN_MISSING_SIGNATURE,
            SemanticErrorType::UnknownFunction => error_codes::SEM_UNKNOWN_FUNCTION,
            SemanticErrorType::UnsupportedStdlibOperation => error_codes::SEM_UNSUPPORTED_STDLIB,
            SemanticErrorType::Other(_) => error_codes::SEM_INVALID_OPERATION,
        };

        let mut builder = DiagnosticBuilder::new(error_code, message);
        if let Some(span) = span {
            builder = builder.primary_span(span);
        }
        self.diagnostics.emit(builder.build());
    }

    fn add_ownership_error(&mut self, message: String, code: ErrorCode, span: Option<Span>) {
        use crate::diagnostic::DiagnosticBuilder;
        // AO-SEMANTIC-FABRICATED-SPAN-01: no invented `(current_line, 1)`;
        // absent stays absent.
        let mut builder = DiagnosticBuilder::new(code, message);
        if let Some(span) = span {
            builder = builder.primary_span(span);
        }
        self.diagnostics.emit(builder.build());
    }

    fn current_scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().unwrap_or_else(|| {
            // INV-S2: Scope stack must never be empty
            // If empty, this indicates a critical invariant violation
            panic!("[ICE-019] INV-S2 violated: Scope stack empty")
        })
    }

    // ==================== نظام الملكية والمراجع (الرسمي) ====================
    // نستخدم OwnershipSystem من ownership.rs كالنظام الرسمي

    fn push_scope(&mut self) {
        // استخدام نظام الملكية الرسمي
        self.ownership.enter_scope();
        // أيضاً إدارة الـ scope القديم للتوافق
        let parent = self.scopes.last().cloned().unwrap_or_else(|| Scope::new());
        self.scopes.push(Scope::new_child(Box::new(parent)));
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
        // استخدام نظام الملكية الرسمي
        self.ownership.exit_scope();
    }

    // ==================== نظام الملكية (Ownership) ====================

    /// إضافة استعارة لمتغير - نستخدم OwnershipSystem الرسمي
    pub fn add_borrow(
        &mut self,
        owner_name: &str,
        _borrower_name: String,
        borrow_kind: BorrowKind,
    ) -> Result<(), String> {
        // استخدام نظام الملكية الرسمي — ميت: لا مستدعٍ في src/ أو tests/ (grep شامل)
        let _dead_span = Span::new(0, 0); // ← sentinel صادق: كتابات دفاتر لا عرض

        // Get or create LocalId for the owner
        let local_id = self.local_id_for(owner_name).unwrap_or(self.next_local_id);

        match self
            .ownership
            .borrow(local_id, owner_name, borrow_kind, _dead_span)
        {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("{}: {:?}", e, owner_name)),
        }
    }

    /// الحصول على LocalId للمتغير أو إنشاء واحد جديد
    fn get_or_create_local_id(&mut self, name: &str) -> LocalId {
        // Search innermost-first: a callee body sees its own bindings before any
        // enclosing function's, so a same-named caller local is not reused here.
        if let Some(id) = self.local_id_for(name) {
            return id;
        }
        self.create_local_id(name)
    }

    /// Bind a freshly declared name in the current function body, shadowing any
    /// outer binding of the same name.
    fn bind_local_id(&mut self, name: &str) -> LocalId {
        if let Some(id) = self
            .var_local_id_scopes
            .last()
            .and_then(|scope| scope.get(name))
            .copied()
        {
            return id;
        }
        self.create_local_id(name)
    }

    fn create_local_id(&mut self, name: &str) -> LocalId {
        // إذا لم يكن المتغير معرّفاً في هذا النطاق، أنشئ LocalId مؤقتاً في أضيق نطاق
        // سيتم الإبلاغ عن الخطأ لاحقاً عند التحقق من استخدام المتغير
        let id = self.next_local_id;
        self.next_local_id += 1;
        if let Some(scope) = self.var_local_id_scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
        id
    }

    fn local_id_for(&self, name: &str) -> Option<LocalId> {
        self.var_local_id_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .copied()
    }

    /// I11.0.5 Phase 4.4A.2: Get or create TypeId for an instantiated struct name
    /// Uses CanonicalSymbolTable for canonical identity resolution
    fn get_or_create_type_id_for_instantiated_struct(
        &mut self,
        name: &str,
    ) -> crate::symbol_identity::TypeId {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).symbols.get_or_create_type_id(name) }
        } else {
            // Fallback: use the local arena
            self.arena.symbols.get_or_create_type_id(name)
        }
    }

    /// التحقق من إمكانية القراءة
    pub fn check_read(&mut self, name: &str) -> Result<(), String> {
        // استخدام نظام الملكية الرسمي
        let local_id = self.get_or_create_local_id(name);
        if self.ownership.is_moved(local_id) {
            Err(format!("لا يمكن قراءة '{}' لأنه تم نقله", name))
        } else {
            Ok(())
        }
    }

    /// التحقق من إمكانية الكتابة
    pub fn check_write(&mut self, name: &str) -> Result<(), String> {
        // استخدام نظام الملكية الرسمي
        let local_id = self.get_or_create_local_id(name);
        if self.ownership.is_moved(local_id) {
            Err(format!("لا يمكن كتابة '{}' لأنه تم نقله", name))
        } else {
            Ok(())
        }
    }

    /// AO-LOOP-MOVE-01 (legacy pipeline) — a whole-local move inside a loop body
    /// is a use-after-move on the following iteration.
    ///
    /// The mirror of `OwnershipPass::check_loop_body_moves`: the front-end walk
    /// visits a loop body once, so `دالة main() { متغير س = "نص"; طالما(..) { متغير ص = س } }`
    /// left the analyzer with no complaint even though the second iteration reads
    /// an already-moved value. The default CLI path is this pipeline, so leaving
    /// it silent would keep the fail-open that
    /// `sh_ownsec_01_adversarial::ownsec_10_move_in_loop_body_rejected` measures on
    /// the arena path.
    ///
    /// Same conservative stance as the arena: locals that only appear inside the
    /// body own a fresh value every iteration (they are absent from `entry.owners`),
    /// a re-initialization clears the moved flag before the snapshot is taken, and
    /// exit reachability (`اكسر`) is not proven, so a body move is reported anyway.
    /// Call arguments are not transfers here — the front-end duplicates the source
    /// for a value read (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01) — and `ارجع` does not
    /// mark a move in this pipeline, so neither needs an exemption set.
    fn check_loop_body_moves(&mut self, entry: &crate::ownership::OwnershipSnapshot) {
        let post = self.ownership.take_snapshot();
        let newly_moved: Vec<crate::ownership::LocalId> = post
            .moved_variables
            .difference(&entry.moved_variables)
            .copied()
            .filter(|local| entry.owners.contains_key(local))
            .collect();
        for local in newly_moved {
            let name = self
                .ownership
                .get_variable_name(local)
                .unwrap_or_else(|| format!("الموضع {local}"));
            self.add_ownership_error(
                format!(
                    "نقل داخل جسم حلقة: قيمة المتغير '{name}' تُنقل في كل تكرار، فاستعماله في التكرار التالي استعمالٌ لقيمة منقولة"
                ),
                error_codes::OWN_USE_AFTER_MOVE,
                // D-3 (M3): the difference of two ownership snapshots names a
                // local, not a source site; the snapshot does not retain the
                // move's span, so no position is available to print.
                None,
            );
        }
    }

    /// نقل المتغير - نستخدم OwnershipSystem الرسمي
    pub fn move_variable(&mut self, name: &str) {
        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): dead method — no callers anywhere.
        let _dead_span = Span::new(0, 0); // ← sentinel صادق: كتابات دفاتر لا عرض

        let local_id = self.get_or_create_local_id(name);

        // Mark as moved directly — the destination tracking is handled by
        // the MIR lowering (Operand::Move). At the semantic level we only
        // need to mark the source variable as moved so subsequent reads/writes
        // are rejected. We pass local_id as both source and destination because
        // move_variable() validates the source state; the destination ownership
        // is transferred to a synthetic target to avoid polluting real variables.
        let _ = self.ownership.move_variable(
            local_id,
            local_id,
            crate::ownership::Location::from_span(&_dead_span),
        );
    }

    /// التحقق إذا كان المتغير قد تم نقله - نستخدم OwnershipSystem الرسمي
    pub fn is_moved(&self, name: &str) -> bool {
        if let Some(local_id) = self.local_id_for(name) {
            self.ownership.is_moved(local_id)
        } else {
            false
        }
    }

    // تحليل البرنامج الكامل
    /// Derive ParamOwnership from a raw type annotation string (used in first-pass registration)
    fn derive_param_ownership_from_str(s: &str) -> ParamOwnership {
        // AO-OWNERSHIP-SIGNATURE-AXIS-01: the rule lives once, on
        // `ParamOwnership`, so the legacy analyzer and the arena cannot drift.
        ParamOwnership::from_type_annotation(s)
    }

    /// First-pass: register ownership signature for a FunctionStatement from raw AST types
    fn pre_register_function_signature(&mut self, stmt: &FunctionStatement) {
        let func_name = stmt.name.value.clone();
        let mut sig = FunctionOwnershipSignature::new(func_name);
        for param in &stmt.parameters {
            let ownership = match &param.param_type {
                Some(type_id) => Self::derive_param_ownership_from_str(&type_id.value),
                None => ParamOwnership::Move,
            };
            sig.add_param(ownership);
        }
        self.ownership.register_function_signature(sig);
    }

    /// First-pass: register ownership signature for an ExternStatement from raw AST types
    fn pre_register_extern_signature(&mut self, stmt: &ExternStatement) {
        let func_name = stmt.name.value.clone();
        let mut sig = FunctionOwnershipSignature::new(func_name);
        for type_id in &stmt.parameter_types {
            let ownership = Self::derive_param_ownership_from_str(&type_id.value);
            sig.add_param(ownership);
        }
        sig.set_return_ownership(ParamOwnership::Move);
        self.ownership.register_function_signature(sig);
    }

    /// Insert a function into the active storage (arena if available, else pending buffer).
    fn add_function(&mut self, name: String, params: Vec<ShahinType>, ret: ShahinType) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_function_legacy(&name, params, ret);
            });
        } else {
            self.pending_functions.push(PendingFunctionRegistration {
                name,
                params,
                return_type: ret,
            });
        }
    }

    /// Look up a function from the active storage.
    fn get_function(&self, name: &str) -> Option<(Vec<ShahinType>, ShahinType)> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_function_legacy(name) }
        } else {
            self.pending_functions
                .iter()
                .find(|f| f.name == name)
                .map(|f| (f.params.clone(), f.return_type.clone()))
        }
    }

    /// Check if a function exists in the active storage.
    fn has_function(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_function_legacy(name) }
        } else {
            self.pending_functions.iter().any(|f| f.name == name)
        }
    }

    /// Iterate over all functions in the active storage.
    fn for_each_function(&self, mut f: impl FnMut(&str, &[ShahinType], &ShahinType)) {
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_function_registry_legacy() };
            for (name, params, ret) in items {
                f(&name, &params, &ret);
            }
        } else {
            for reg in &self.pending_functions {
                f(&reg.name, &reg.params, &reg.return_type);
            }
        }
    }

    // ── Function return type helpers (transitional) ────────────────
    // SSOT: function_registry in Arena. This helper provides read access
    // to the Arena when available, falling back to self.function_return_types.
    // I11.0.5 Phase 4.4A.2: Canonical identity-based access via FunctionId

    fn add_function_return_type(&mut self, name: String, ret_type: ShahinType) {
        // Always write to the legacy fallback (needed by ast_to_mir's @name lookups)
        self.function_return_types
            .insert(name.clone(), ret_type.clone());
        self.function_return_types
            .insert(format!("@{}", name), ret_type);
        // I11.0.5 Phase 4.4A.2: Also register in canonical map if FunctionId available
        // Note: FunctionId must be obtained from CanonicalSymbolTable via name resolution
    }

    fn has_function_return_type(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            let found = unsafe { (*arena).lookup_function_return_type_legacy(name).is_some() };
            found
                || self.function_return_types.contains_key(name)
                || self
                    .function_return_types
                    .contains_key(&format!("@{}", name))
        } else {
            self.function_return_types.contains_key(name)
                || self
                    .function_return_types
                    .contains_key(&format!("@{}", name))
        }
    }

    // ── Struct helpers (transitional, mirror defined_functions pattern) ──

    pub fn add_struct(&mut self, name: String, fields: Vec<(String, ShahinType)>) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_struct_legacy(&name, fields);
            });
        } else {
            if let Some(slot) = self.pending_structs.iter_mut().find(|(n, _)| n == &name) {
                slot.1 = fields;
            } else {
                self.pending_structs.push((name, fields));
            }
        }
    }

    fn get_struct(&self, name: &str) -> Option<Vec<(String, ShahinType)>> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_struct_legacy(name) }
        } else {
            self.pending_structs
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, fields)| fields.clone())
        }
    }

    fn has_struct(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_struct_legacy(name) }
        } else {
            self.pending_structs.iter().any(|(n, _)| n == name)
        }
    }

    /// Build a snapshot HashMap from all structs (arena + pending) for external callers.
    /// Used by the legacy MIR generation path.
    pub fn get_structs_snapshot(&self) -> HashMap<String, Vec<(String, ShahinType)>> {
        let mut map = HashMap::new();
        self.for_each_struct(|name, fields| {
            map.insert(name.to_string(), fields.to_vec());
        });
        map
    }

    pub fn get_enums_snapshot(&self) -> HashMap<String, Vec<EnumVariantInfo>> {
        let mut map = HashMap::new();
        self.for_each_enum(|name, variants| {
            map.insert(name.to_string(), variants.to_vec());
        });
        map
    }

    /// Build a snapshot HashMap from all function return types (arena SSOT + fallback).
    /// Includes both `name` and `@name` entries needed by ast_to_mir's internal lookups.
    /// Used by the legacy MIR/IR generation path.
    pub fn get_function_return_types_snapshot(&self) -> HashMap<String, ShahinType> {
        let mut map = HashMap::new();
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_function_registry_legacy() };
            for (name, _params, ret_type) in items {
                map.insert(name.clone(), ret_type.clone());
                map.insert(format!("@{}", name), ret_type);
            }
        } else {
            map = self.function_return_types.clone();
        }
        map
    }

    /// Canonical snapshot: function return types by FunctionId
    /// I11.0.5 Phase 4.4A.2: Primary canonical API for MIR generation
    pub fn get_function_return_types_snapshot_by_id(
        &self,
    ) -> HashMap<crate::symbol_identity::FunctionId, ShahinType> {
        let mut map = HashMap::new();
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_function_registry_by_id() };
            for (func_id, _params, ret_type) in items {
                map.insert(func_id, ret_type);
            }
        } else {
            map = self.function_return_types_by_id.clone();
        }
        map
    }

    /// Build a snapshot HashMap from all instantiated struct types (legacy String-based).
    pub fn get_instantiated_struct_types_snapshot(&self) -> HashMap<String, ShahinType> {
        self.instantiated_struct_types.clone()
    }

    /// Canonical snapshot: instantiated struct types by TypeId
    /// I11.0.5 Phase 4.4A.2: Primary canonical API for MIR generation
    pub fn get_instantiated_struct_types_snapshot_by_id(
        &self,
    ) -> HashMap<crate::symbol_identity::TypeId, ShahinType> {
        self.instantiated_struct_types_by_id.clone()
    }

    /// Build a snapshot HashMap from all required instantiations.
    pub fn get_required_instantiations_snapshot(
        &self,
    ) -> HashMap<String, HashSet<Vec<ShahinType>>> {
        self.required_instantiations.clone()
    }

    /// Get the runtime ABI registry (P1)
    pub fn runtime_abi_registry(&self) -> Option<&crate::runtime_abi::RuntimeAbiRegistry> {
        self.runtime_abi_registry.as_ref()
    }

    /// Verify runtime ABI invariants (P1)
    pub fn verify_runtime_abi(&self) -> Vec<String> {
        if let Some(registry) = &self.runtime_abi_registry {
            registry.verify_all()
        } else {
            Vec::new()
        }
    }

    fn for_each_struct(&self, mut f: impl FnMut(&str, &[(String, ShahinType)])) {
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_structs_legacy() };
            for (name, fields) in items {
                f(&name, &fields);
            }
        } else {
            for (name, fields) in &self.pending_structs {
                f(name, fields);
            }
        }
    }

    // ── Enum helpers (transitional, same pattern as structs) ───────

    pub fn add_enum(&mut self, name: String, variants: Vec<EnumVariantInfo>) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_enum_legacy(&name, variants);
            });
        } else {
            self.pending_enums.push((name, variants));
        }
    }

    pub fn get_enum(&self, name: &str) -> Option<Vec<EnumVariantInfo>> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_enum_legacy(name) }
        } else {
            self.pending_enums
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        }
    }

    fn has_enum(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_enum_legacy(name) }
        } else {
            self.pending_enums.iter().any(|(n, _)| n == name)
        }
    }

    fn for_each_enum(&self, mut f: impl FnMut(&str, &[EnumVariantInfo])) {
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_enums_legacy() };
            for (name, variants) in items {
                f(&name, &variants);
            }
        } else {
            for (name, variants) in &self.pending_enums {
                f(name, variants);
            }
        }
    }

    // ── Struct Methods helpers (transitional, same pattern) ──────────

    fn add_struct_method(
        &mut self,
        struct_name: &str,
        method_name: &str,
        param_types: Vec<ShahinType>,
        return_type: ShahinType,
    ) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_struct_method_legacy(
                    struct_name,
                    method_name,
                    param_types,
                    return_type,
                );
            });
        } else {
            self.pending_struct_methods
                .entry(struct_name.to_string())
                .or_insert_with(HashMap::new)
                .insert(method_name.to_string(), (param_types, return_type));
        }
    }

    fn set_struct_methods(
        &mut self,
        struct_name: &str,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
    ) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_struct_methods_bulk_legacy(struct_name, methods);
            });
        } else {
            self.pending_struct_methods
                .insert(struct_name.to_string(), methods);
        }
    }

    fn get_struct_method(
        &self,
        struct_name: &str,
        method_name: &str,
    ) -> Option<(Vec<ShahinType>, ShahinType)> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_struct_method_legacy(struct_name, method_name) }
        } else {
            self.pending_struct_methods
                .get(struct_name)?
                .get(method_name)
                .cloned()
        }
    }

    fn has_struct_methods_for_struct(&self, struct_name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_struct_methods_legacy(struct_name) }
        } else {
            self.pending_struct_methods.contains_key(struct_name)
        }
    }

    fn iter_struct_methods(&self) -> Vec<(String, HashMap<String, (Vec<ShahinType>, ShahinType)>)> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).iter_struct_methods_legacy() }
        } else {
            self.pending_struct_methods
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        }
    }

    // ── Destructor helper (transitional) ────────────────────────────

    fn register_destructor(&mut self, type_name: &str, destructor_name: &str) {
        self.with_arena_mut(|arena| {
            arena.register_destructor(type_name, destructor_name);
        });
    }

    // ── Trait helpers (transitional) ────────────────────────────────

    fn add_trait(&mut self, name: String, info: TraitInfo) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_trait_legacy(&name, info);
            });
        } else {
            self.pending_traits.retain(|(n, _)| n != &name);
            self.pending_traits.push((name, info));
        }
    }

    fn get_trait(&self, name: &str) -> Option<&TraitInfo> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_trait_legacy(name) }
        } else {
            self.pending_traits
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v)
        }
    }

    fn has_trait(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_trait_legacy(name) }
        } else {
            self.pending_traits.iter().rev().any(|(n, _)| n == name)
        }
    }

    // ── Trait Impl helpers (transitional) ───────────────────────────

    fn add_trait_impl(
        &mut self,
        trait_name: String,
        struct_name: String,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
        span: Option<Span>,
    ) {
        // Check for duplicate impl
        if self.has_trait_impl(&trait_name, &struct_name) {
            self.add_error(
                format!(
                    "تطبيق مكرر: السمة '{}' مطبقة بالفعل على النوع '{}'",
                    trait_name, struct_name
                ),
                span,
                SemanticErrorType::DuplicateImpl,
            );
            return;
        }
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_trait_impl_legacy(&trait_name, &struct_name, methods);
            });
        } else {
            self.pending_trait_impls
                .push((trait_name, struct_name, methods));
        }
    }

    fn has_trait_impl(&self, trait_name: &str, struct_name: &str) -> bool {
        let trait_names = [
            trait_name.to_string(),
            Self::normalize_arabic_name(trait_name),
        ];
        let struct_names = [
            struct_name.to_string(),
            Self::normalize_arabic_name(struct_name),
        ];
        let arena_has_impl = self.arena_for_analysis.map_or(false, |arena| unsafe {
            trait_names.iter().any(|trait_candidate| {
                struct_names.iter().any(|struct_candidate| {
                    (*arena).has_trait_impl_legacy(trait_candidate, struct_candidate)
                })
            })
        });
        arena_has_impl
            || self.pending_trait_impls.iter().any(|(t, s, _)| {
                trait_names.iter().any(|candidate| candidate == t)
                    && struct_names.iter().any(|candidate| candidate == s)
            })
    }

    fn for_each_trait_impl(
        &self,
        mut f: impl FnMut(
            &str,
            &HashMap<
                String,
                (
                    crate::trait_checker::ImplOrigin,
                    HashMap<String, (Vec<ShahinType>, ShahinType)>,
                ),
            >,
        ),
    ) {
        if let Some(arena) = self.arena_for_analysis {
            let items = unsafe { (*arena).iter_trait_impls_legacy() };
            for (trait_name, impls) in items {
                f(&trait_name, &impls);
            }
        } else {
            // Group pending entries by trait name
            let mut grouped: HashMap<
                &str,
                HashMap<&str, &HashMap<String, (Vec<ShahinType>, ShahinType)>>,
            > = HashMap::new();
            for (t, s, m) in &self.pending_trait_impls {
                grouped.entry(t).or_default().insert(s, m);
            }
            // Convert to expected format (wrap with ImplOrigin::Local for pending impls)
            let grouped_owned: HashMap<
                String,
                HashMap<
                    String,
                    (
                        crate::trait_checker::ImplOrigin,
                        HashMap<String, (Vec<ShahinType>, ShahinType)>,
                    ),
                >,
            > = grouped
                .into_iter()
                .map(|(t, inner)| {
                    let inner_owned = inner
                        .into_iter()
                        .map(|(s, m)| {
                            (
                                s.to_string(),
                                (crate::trait_checker::ImplOrigin::Local, (*m).clone()),
                            )
                        })
                        .collect();
                    (t.to_string(), inner_owned)
                })
                .collect();
            for (trait_name, impls) in &grouped_owned {
                f(trait_name, impls);
            }
        }
    }

    // ── Generic Struct helpers (transitional) ───────────────────────

    fn add_generic_struct(&mut self, name: String, params: Vec<GenericParamInfo>) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_generic_struct_legacy(&name, params);
            });
        } else {
            self.pending_generic_structs.retain(|(n, _)| n != &name);
            self.pending_generic_structs.push((name, params));
        }
    }

    fn get_generic_struct(&self, name: &str) -> Option<&[GenericParamInfo]> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_generic_struct_legacy(name) }
        } else {
            self.pending_generic_structs
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_slice())
        }
    }

    fn has_generic_struct(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_generic_struct_legacy(name) }
        } else {
            self.pending_generic_structs
                .iter()
                .rev()
                .any(|(n, _)| n == name)
        }
    }

    // ── Generic Function helpers (transitional) ─────────────────────

    fn add_generic_function(&mut self, name: String, params: Vec<GenericParamInfo>) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_generic_function_legacy(&name, params);
            });
        } else {
            self.pending_generic_functions.retain(|(n, _)| n != &name);
            self.pending_generic_functions.push((name, params));
        }
    }

    fn get_generic_function(&self, name: &str) -> Option<&[GenericParamInfo]> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_generic_function_legacy(name) }
        } else {
            self.pending_generic_functions
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_slice())
        }
    }

    fn has_generic_function(&self, name: &str) -> bool {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).has_generic_function_legacy(name) }
        } else {
            self.pending_generic_functions
                .iter()
                .rev()
                .any(|(n, _)| n == name)
        }
    }

    // ── Generic Enum helpers (transitional) ─────────────────────────

    fn add_generic_enum(&mut self, name: String, params: Vec<GenericParamInfo>) {
        if self.arena_for_analysis.is_some() {
            self.with_arena_mut(|arena| {
                arena.register_generic_enum_legacy(&name, params);
            });
        } else {
            self.pending_generic_enums.retain(|(n, _)| n != &name);
            self.pending_generic_enums.push((name, params));
        }
    }

    fn get_generic_enum(&self, name: &str) -> Option<&[GenericParamInfo]> {
        if let Some(arena) = self.arena_for_analysis {
            unsafe { (*arena).lookup_generic_enum_legacy(name) }
        } else {
            self.pending_generic_enums
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_slice())
        }
    }

    /// Run semantic analysis, storing function metadata in the provided
    /// SemanticArena. This is the canonical analysis path.
    pub fn analyze_with_arena(
        &mut self,
        program: &Program,
        arena: &mut crate::semantic_arena::SemanticArena,
    ) {
        // Flush any pre-registered structs (from new()) into the arena
        let pending = std::mem::take(&mut self.pending_structs);
        for (name, fields) in pending {
            arena.register_struct_legacy(&name, fields);
        }
        // INV-12: After flush, pending buffers must be empty — Arena is the sole owner
        debug_assert!(self.pending_structs.is_empty());

        // Flush any pre-registered functions (from new() or pre-analysis) into the arena
        let pending_fns = std::mem::take(&mut self.pending_functions);
        for reg in pending_fns {
            arena.register_function_legacy(&reg.name, reg.params, reg.return_type);
        }
        // INV-12, INV-13: Registration Queues are ephemeral
        debug_assert!(self.pending_functions.is_empty());

        // Flush any pre-registered struct methods into the arena
        let pending_sm = std::mem::take(&mut self.pending_struct_methods);
        for (struct_name, methods) in pending_sm {
            arena.register_struct_methods_bulk_legacy(&struct_name, methods);
        }
        debug_assert!(self.pending_struct_methods.is_empty());

        // Flush any pre-registered enums into the arena
        let pending_enums = std::mem::take(&mut self.pending_enums);
        for (name, variants) in pending_enums {
            arena.register_enum_legacy(&name, variants);
        }
        debug_assert!(self.pending_enums.is_empty());

        // Flush traits
        let pending_traits = std::mem::take(&mut self.pending_traits);
        for (name, info) in pending_traits {
            arena.register_trait_legacy(&name, info);
        }
        debug_assert!(self.pending_traits.is_empty());

        // Flush trait impls (group by trait name)
        let pending_trait_impls = std::mem::take(&mut self.pending_trait_impls);
        let mut grouped_trait_impls: HashMap<
            String,
            HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>,
        > = HashMap::new();
        for (trait_name, struct_name, methods) in pending_trait_impls {
            grouped_trait_impls
                .entry(trait_name)
                .or_default()
                .insert(struct_name, methods);
        }
        for (trait_name, impls_for_trait) in grouped_trait_impls {
            for (struct_name, methods) in impls_for_trait {
                arena.register_trait_impl_legacy(&trait_name, &struct_name, methods);
            }
        }
        debug_assert!(self.pending_trait_impls.is_empty());

        // Flush generic structs
        let pending_generic_structs = std::mem::take(&mut self.pending_generic_structs);
        for (name, params) in pending_generic_structs {
            arena.register_generic_struct_legacy(&name, params);
        }
        debug_assert!(self.pending_generic_structs.is_empty());

        // Flush generic functions
        let pending_generic_functions = std::mem::take(&mut self.pending_generic_functions);
        for (name, params) in pending_generic_functions {
            arena.register_generic_function_legacy(&name, params);
        }
        debug_assert!(self.pending_generic_functions.is_empty());

        // Flush generic enums
        let pending_generic_enums = std::mem::take(&mut self.pending_generic_enums);
        for (name, params) in pending_generic_enums {
            arena.register_generic_enum_legacy(&name, params);
        }
        debug_assert!(self.pending_generic_enums.is_empty());

        self.arena_for_analysis = Some(arena as *mut _);
        self.analyze_inner(program);
        // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): re-derive type properties
        // now that every `نسخ_مباشر` impl has been registered. The legacy path
        // materializes move facts from this map after analysis returns, so a
        // stale Copy/Move class here would fabricate or suppress moves.
        arena.refresh_type_properties();

        // Cycle detection for super trait graph
        // I11.0.5 Phase 4.4B.2.1: TODO: Implement canonical cycle detection using SymbolTraitInfoRegistry
        // Legacy cycle detection is now test-only (#[cfg(test)])
        // For now, skip cycle detection in production until canonical version is implemented

        // Trait coherence validation
        let coherence_errors =
            crate::trait_checker::check_trait_coherence((*arena).get_trait_impls());
        for err in coherence_errors {
            let td: crate::trait_diagnostics::TraitDiagnostic = (&err).into();
            // D-3 (M3): trait-coherence diagnostics are whole-program facts
            // (the diagnostic model carries no source site for them); `None`
            // is honest here, not a withheld known position.
            self.add_error(td.message(), None, SemanticErrorType::DuplicateImpl);
        }

        self.arena_for_analysis = None;
    }

    /// Backward-compatible analyze (for tests). Uses pending buffers internally.
    /// Backward-compatible analyze. Backed by an internally-owned arena so
    /// generic struct literals instantiate through the arena authority.
    ///
    /// The arena dies with this call, but legacy consumers
    /// (`get_enums_snapshot`, `get_structs_snapshot`, and the import-visibility
    /// copy) read the pending buffers once no arena is attached. Carry the
    /// analyzed type declarations across before the arena drops — otherwise
    /// every imported enum/struct vanishes from the legacy snapshots
    /// (measured: `enum_defs` empty for `compiler/lexer.sha`, whose `مفردة`
    /// enum is declared in the imported `compiler/token.sha`).
    pub fn analyze(&mut self, program: &Program) {
        let mut arena = crate::semantic_arena::SemanticArena::new();
        arena.set_pool(crate::intern::InternPool::new());
        if !self.stdlib_header.is_empty() {
            arena.set_stdlib_prelude(&self.stdlib_header);
        }
        self.analyze_with_arena(program, &mut arena);
        for (name, variants) in arena.iter_enums_legacy() {
            if !self.pending_enums.iter().any(|(existing, _)| existing == &name) {
                self.pending_enums.push((name, variants));
            }
        }
        for (name, fields) in arena.iter_structs_legacy() {
            if !self.pending_structs.iter().any(|(existing, _)| existing == &name) {
                self.pending_structs.push((name, fields));
            }
        }
    }

    /// Shared analysis logic, called by both analyze() and analyze_with_arena().
    fn analyze_inner(&mut self, program: &Program) {

        // Phase 0: Pre-register all top-level function/extern names in the GLOBAL
        // scope so that forward references resolve. When stdlib is concatenated
        // with user code, a stdlib function may call another function defined
        // later in the concatenated source. Without this pass, that call fails
        // with SEM_UNDEFINED_VARIABLE (E20001) because the callee isn't yet in scope.
        self.current_line = 0;
        self.discovered_functions.clear();
        // Pre-register all top-level structs so that function return types
        // referencing them resolve correctly in Phase 0.
        for stmt in &program.statements {
            let any = stmt.as_any();
            if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
                self.analyze_struct_statement(struct_stmt);
            }
        }
        self.pre_registered_functions.clear();
        for stmt in &program.statements {
            self.current_line += 1;
            let any = stmt.as_any();
            if let Some(func_stmt) = any.downcast_ref::<FunctionStatement>() {
                let func_name = func_stmt.name.value.clone();
                self.discovered_functions.push(func_name.clone());
                let param_types: Vec<ShahinType> = func_stmt
                    .parameters
                    .iter()
                    .map(|p| {
                        p.param_type
                            .as_ref()
                            .map(|t| self.string_to_type(&t.value))
                            .unwrap_or(ShahinType::Unknown)
                    })
                    .collect();
                let ret_type = func_stmt
                    .return_type
                    .as_ref()
                    .map(|t| self.string_to_type(&t.value))
                    .unwrap_or_else(|| {
                        if Self::function_returns_a_value(&func_stmt.body) {
                            // Share this inference variable with calls that
                            // appear before the function definition. The body
                            // later unifies it with the concrete return type.
                            self.new_type_var()
                        } else {
                            ShahinType::Void
                        }
                    });
                let func_type = ShahinType::Function(param_types, Box::new(ret_type));
                self.scopes[0].redefine(func_name.clone(), func_type);
                self.pre_registered_functions.insert(func_name);
            } else if let Some(extern_stmt) = any.downcast_ref::<ExternStatement>() {
                let func_name = extern_stmt.name.value.clone();
                self.discovered_functions.push(func_name.clone());
                let param_types: Vec<ShahinType> = extern_stmt
                    .parameter_types
                    .iter()
                    .map(|t| self.string_to_type(&t.value))
                    .collect();
                let ret_type = extern_stmt
                    .return_type
                    .as_ref()
                    .map(|t| self.string_to_type(&t.value))
                    .unwrap_or(ShahinType::Void);
                let func_type = ShahinType::UnsafeFunction(param_types, Box::new(ret_type));
                self.scopes[0].redefine(func_name.clone(), func_type);
                self.pre_registered_functions.insert(func_name);
            }
        }

        // Phase 1: Pre-register all function signatures (without analyzing bodies)
        // This ensures every function call has a FunctionOwnershipSignature available
        // when its body is analyzed in Phase 2 (single source of truth ownership).
        self.current_line = 0;
        self.discovered_functions.clear();
        for stmt in &program.statements {
            self.current_line += 1;
            let any = stmt.as_any();
            if let Some(func_stmt) = any.downcast_ref::<FunctionStatement>() {
                self.discovered_functions.push(func_stmt.name.value.clone());
                self.pre_register_function_signature(func_stmt);
            } else if let Some(extern_stmt) = any.downcast_ref::<ExternStatement>() {
                self.discovered_functions
                    .push(extern_stmt.name.value.clone());
                self.pre_register_extern_signature(extern_stmt);
            }
        }

        // Phase 2: Full semantic analysis
        self.current_line = 0;
        for stmt in &program.statements {
            self.current_line += 1;
            self.analyze_statement(stmt.as_ref());
        }

        // ============================================================
        // Post-analysis: validate ownership system completeness
        // ============================================================

        // 1. Validate all lifetimes (check for use-after-lifetime, borrow-after-lifetime)
        let lifetime_errors = self.ownership.validate_all_lifetimes();
        for err in lifetime_errors {
            // M3 (D-3): the error carries the use/borrow site; print it.
            let span = Self::ownership_error_span(&err);
            self.add_ownership_error(format!("{}", err), error_codes::OWN_CANNOT_BORROW, span);
        }

        // 2. Validate lifetime constraints ('a: 'b outlives relationships)
        let constraint_errors = self.ownership.validate_lifetime_constraints();
        for err in constraint_errors {
            let span = Self::ownership_error_span(&err);
            self.add_ownership_error(format!("{}", err), error_codes::OWN_CANNOT_BORROW, span);
        }

        // 3. Validate the entire program ownership state
        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): عقدة البرنامج نفسها هي مصدر
        // الموضع؛ الغياب الصادق = حارس (0,0) الموثّق (Location::dummy).
        let node_span = self.span_of(&program.span);
        let final_span = node_span.unwrap_or_else(|| crate::ast::Span::new(0, 0));
        let program_errors = self.ownership.validate_program(final_span);
        for err in program_errors {
            let span = Self::ownership_error_span(&err);
            self.add_ownership_error(format!("{}", err), error_codes::OWN_USE_AFTER_MOVE, span);
        }

        // 4. Signature coverage validation — every discovered function must have a
        //    FunctionOwnershipSignature (Phase 1 guarantee).
        self.validate_ownership_signatures();

        if self.diagnostics.has_errors() {
            for error in self.diagnostics.diagnostics() {
            }
        } else {
        }
    }

    /// Validate that every discovered function has a FunctionOwnershipSignature.
    /// A missing signature is a compiler-internal bug, not a user error.
    pub fn validate_ownership_signatures(&mut self) {
        let mut missing_sigs: Vec<String> = Vec::new();
        for func_name in &self.discovered_functions {
            if self
                .ownership
                .function_signatures()
                .get(func_name)
                .is_none()
            {
                missing_sigs.push(func_name.clone());
            }
        }

        // E0.3.4: Debug println removed — ownership validation proceeds silently.
        // Missing signatures are reported as errors via add_error() below.

        if !missing_sigs.is_empty() {
            for name in &missing_sigs {
                self.add_error(
                    format!(
                        "Compiler Internal Error — Missing ownership signature for function '{}'. This indicates a compiler registration bug.",
                        name
                    ),
                    // D-3 (M3): a whole-program registration gap, not a source
                    // site. This pass holds function NAMES, not their nodes, so
                    // there is no honest position to print; `None` states that.
                    None,
                    SemanticErrorType::OwnershipSignatureMissing,
                );
            }
        }
    }

    fn analyze_statement(&mut self, stmt: &dyn Statement) {
        let any = stmt.as_any();

        if let Some(var_stmt) = any.downcast_ref::<VarStatement>() {
            self.analyze_var_statement(var_stmt);
        } else if let Some(const_stmt) = any.downcast_ref::<ConstStatement>() {
            // #176 (AO-TOPLEVEL-INIT-NOT-EXECUTED-01): the legacy analyzer had
            // no `ثابت` arm, so a declared constant was reported as
            // «المتغير '…' غير معرّف» (E20001) on every read even though the
            // arena route analyzes the same source cleanly. Bind it through the
            // declaration path; immutability enforcement is a separate open
            // defect on BOTH routes (assignment to a constant currently lowers
            // as a store on the arena too).
            self.analyze_const_statement(const_stmt);
        } else if let Some(expr_stmt) = any.downcast_ref::<ExpressionStatement>() {
            self.analyze_expression_statement(expr_stmt);
        } else if let Some(block) = any.downcast_ref::<BlockStatement>() {
            self.push_scope();
            for s in &block.statements {
                self.analyze_statement(s.as_ref());
            }
            // Check for dangling references before exiting scope
            // Use ownership system (already deduplicates)
            let dangling_refs = self.ownership.check_dangling_on_scope_exit();
            for (var_name, borrow_location) in dangling_refs {
                self.add_ownership_error(
                    format!(
                        "مؤشر معلق: '{}' يخرج من النطاق لكنه لا يزال مُعار في السطر {}",
                        var_name, borrow_location.start.line
                    ),
                    error_codes::OWN_CANNOT_BORROW,
                    Self::display_span(borrow_location),
                );
            }
            self.pop_scope();
        } else if let Some(ret) = any.downcast_ref::<ReturnStatement>() {
            self.analyze_return_statement(ret);
        } else if let Some(print) = any.downcast_ref::<PrintStatement>() {
            self.analyze_print_statement(print);
        } else if let Some(input) = any.downcast_ref::<InputStatement>() {
            self.analyze_input_statement(input);
        } else if let Some(func) = any.downcast_ref::<FunctionStatement>() {
            self.analyze_function_statement(func);
        } else if let Some(ext) = any.downcast_ref::<ExternStatement>() {
            self.analyze_extern_statement(ext);
        } else if let Some(for_stmt) = any.downcast_ref::<ForStatement>() {
            self.analyze_for_statement(for_stmt);
        } else if let Some(cfor_stmt) = any.downcast_ref::<CForStatement>() {
            self.analyze_c_for_statement(cfor_stmt);
        } else if let Some(unsafe_block) = any.downcast_ref::<UnsafeBlockStatement>() {
            self.analyze_unsafe_block(unsafe_block);
        } else if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
            self.analyze_struct_statement(struct_stmt);
        } else if let Some(enum_stmt) = any.downcast_ref::<EnumStatement>() {
            self.analyze_enum_statement(enum_stmt);
        } else if let Some(impl_stmt) = any.downcast_ref::<ImplStatement>() {
            self.analyze_impl_statement(impl_stmt);
        } else if let Some(trait_stmt) = any.downcast_ref::<TraitStatement>() {
            self.analyze_trait_statement(trait_stmt);
        } else if let Some(impl_trait_stmt) = any.downcast_ref::<ImplTraitStatement>() {
            self.analyze_impl_trait_statement(impl_trait_stmt);
        } else if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            self.analyze_method_call(method_call);
        } else if let Some(import_stmt) = any.downcast_ref::<ImportStatement>() {
            self.analyze_import_statement(import_stmt);
        } else if let Some(break_stmt) = any.downcast_ref::<BreakStatement>() {
            self.analyze_break_statement(break_stmt);
        } else if let Some(continue_stmt) = any.downcast_ref::<ContinueStatement>() {
            self.analyze_continue_statement(continue_stmt);
        } else if let Some(switch_stmt) = any.downcast_ref::<SwitchStatement>() {
            self.analyze_switch_statement(switch_stmt);
        }
    }

    // ==================== Trait Analysis Methods ====================

    fn analyze_trait_statement(&mut self, stmt: &TraitStatement) {
        let trait_name = stmt.name.value.clone();
        let mut methods = Vec::new();

        if stmt.is_public {
            self.public_symbols.insert(trait_name.clone());
        }


        for method in &stmt.methods {
            if method.is_async {
                self.add_ownership_error(
                    "async trait methods are not supported until async trait dispatch and suspension semantics are implemented".to_string(),
                    error_codes::SEM_UNSUPPORTED_ASYNC,
                    self.span_of(&stmt.span),
                );
            }
            let method_name = method.name.value.clone();

            // Convert parameters to types
            let param_types: Vec<ShahinType> = method
                .parameters
                .iter()
                .map(|p| {
                    if let Some(ref ty) = p.param_type {
                        self.string_to_type(&ty.value)
                    } else {
                        ShahinType::Unknown
                    }
                })
                .collect();

            // Convert return type
            let return_type = match &method.return_type {
                Some(ret) => self.string_to_type(&ret.value),
                None => ShahinType::Void,
            };

            methods.push(TraitMethodInfo {
                name: method_name,
                parameters: param_types,
                return_type,
                has_default_impl: method.has_default_impl,
            });
        }

        // Collect associated types
        let mut associated_types = Vec::new();
        for at in &stmt.associated_types {
            associated_types.push(AssociatedTypeInfo {
                name: at.name.value.clone(),
                bounds: at.bounds.iter().map(|b| b.value.clone()).collect(),
                default_type: None,
            });
        }

        // Register the trait
        self.add_trait(
            trait_name.clone(),
            TraitInfo {
                name: trait_name,
                trait_id: None,
                methods,
                has_default_impl: !stmt.methods.iter().all(|m| !m.has_default_impl),
                bounds: stmt.bounds.clone(),
                where_clause: stmt.where_clause.clone(),
                // Traits are object-safe by default (can be used as trait objects)
                is_object_safe: true,
                associated_types,
            },
        );

        if !stmt.associated_types.is_empty() {
        }
    }

    fn analyze_impl_trait_statement(&mut self, stmt: &ImplTraitStatement) {
        let trait_name = stmt.trait_name.value.clone();
        let struct_name = stmt.struct_name.value.clone();


        // I9.3 (D1): Validate declared generic params - repetition rule
        let mut declared_param_names = Vec::new();
        for param in &stmt.type_params {
            let param_name = param.name.value.clone();
            // Repetition rule: check for duplicate param names
            if declared_param_names.contains(&param_name) {
                self.add_error(
                    format!("متغير نوع '{}' معلن أكثر من مرة في نفس التطبيق", param_name),
                    self.span_of(&param.name.span),
                    SemanticErrorType::InvalidOperation,
                );
            } else {
                declared_param_names.push(param_name.clone());
            }
        }

        // I9.3: Validate target_pattern uses only declared params (simple heuristic)
        if !stmt.target_pattern.is_empty() {
            // For patterns like "مصفوفة<ت>", "صندوق<ت>", check that params are declared
            // Full validation will be done in SemanticArena during registration
        }

        // Verify the trait exists (clone to avoid borrow issues)
        let trait_exists = self.has_trait(&trait_name);
        if !trait_exists {
            self.add_error(
                format!("السمة '{}' غير معرَّفة", trait_name),
                self.span_of(&stmt.trait_name.span),
                SemanticErrorType::UndefinedVariable,
            );
            return;
        }

        // Verify the struct exists - check both original and normalized names
        let normalized_struct = Self::normalize_arabic_name(&struct_name);
        let struct_exists = self.has_struct(&struct_name) || self.has_struct(&normalized_struct);
        if !struct_exists {
            self.add_error(
                format!("الهيكل '{}' غير معرَّف", struct_name),
                self.span_of(&stmt.struct_name.span),
                SemanticErrorType::UndefinedVariable,
            );
            return;
        }

        // Get the trait info (clone it)
        let trait_info = self
            .get_trait(&trait_name)
            .cloned()
            .or_else(|| {
                self.get_trait(&Self::normalize_arabic_name(&trait_name))
                    .cloned()
            })
            .unwrap_or_else(|| {
                // Fallback to std trait if not found
                self.get_trait("قابل_للطباعة").cloned().unwrap_or_else(|| {
                    // If std trait also not found, create default
                    TraitInfo {
                        name: String::new(),
                        trait_id: None,
                        methods: vec![],
                        has_default_impl: false,
                        bounds: vec![],
                        where_clause: None,
                        is_object_safe: false,
                        associated_types: vec![],
                    }
                })
            });

        // Create a map for this struct's trait implementation
        let mut impl_methods = HashMap::new();
        let mut implemented_methods: Vec<String> = Vec::new();

        // Analyze each method in the impl
        for method in &stmt.methods {
            if let Some(func_stmt) = method.as_any().downcast_ref::<FunctionStatement>() {
                let method_name = func_stmt.name.value.clone();

                // Check if this method is required by the trait
                let required_method = trait_info.methods.iter().find(|m| m.name == method_name);

                if required_method.is_none() {
                    self.add_error(
                        format!(
                            "الدالة '{}' غير موجودة في السمة '{}'",
                            method_name, trait_name
                        ),
                        self.span_of(&func_stmt.name.span),
                        SemanticErrorType::InvalidOperation,
                    );
                }

                // Create function type
                let param_types: Vec<ShahinType> = func_stmt
                    .parameters
                    .iter()
                    .map(|p| {
                        if let Some(ref ty) = p.param_type {
                            self.string_to_type(&ty.value)
                        } else {
                            ShahinType::Unknown
                        }
                    })
                    .collect();

                let return_type = match &func_stmt.return_type {
                    Some(ret) => self.string_to_type(&ret.value),
                    None => ShahinType::Void,
                };

                // Validate against trait definition
                if let Some(required) = required_method {
                    if param_types.len() != required.parameters.len() {
                        self.add_error(
                            format!(
                                "عدد المعاملات للدالة '{}' لا يتطابق مع السمة '{}' (المتوقع: {}، المستلم: {})",
                                method_name, trait_name, required.parameters.len(), param_types.len()
                            ),
                            self.span_of(&func_stmt.name.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    } else {
                        for (i, (actual, expected)) in param_types
                            .iter()
                            .zip(required.parameters.iter())
                            .enumerate()
                        {
                            if !self.unify(actual.clone(), expected.clone(), None) {
                                self.add_error(
                                    format!(
                                        "نوع المعامل {} في الدالة '{}' لا يتطابق مع السمة '{}'",
                                        i + 1,
                                        method_name,
                                        trait_name
                                    ),
                                    self.span_of(&func_stmt.name.span),
                                    SemanticErrorType::TypeMismatch,
                                );
                            }
                        }
                    }

                    if !self.unify(return_type.clone(), required.return_type.clone(), None) {
                        self.add_error(
                            format!(
                                "نوع الإرجاع للدالة '{}' لا يتطابق مع السمة '{}' (المتوقع: {}، المستلم: {})",
                                method_name, trait_name, required.return_type, return_type
                            ),
                            self.span_of(&func_stmt.name.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }

                impl_methods.insert(method_name.clone(), (param_types, return_type));
                implemented_methods.push(method_name);
            }
        }

        // Verify all required methods are implemented
        // Skip methods that have default implementations
        for required_method in &trait_info.methods {
            if !implemented_methods.contains(&required_method.name) {
                // Only error if the trait method doesn't have a default implementation
                if !required_method.has_default_impl {
                    self.add_error(
                        format!(
                            "الدالة '{}' مطلوبة في السمة '{}' لكنها غير مُطبَّقة",
                            required_method.name, trait_name
                        ),
                        self.span_of(&stmt.span),
                        SemanticErrorType::InvalidOperation,
                    );
                } else {
                }
            }
        }

        // Register the trait method in scope (for static dispatch)
        // Normalize struct name for consistent lookup
        let normalized_struct_for_scope = Self::normalize_arabic_name(&struct_name);
        for (method_name, _) in &impl_methods {
            let _ = self.current_scope().define(
                format!(
                    "{}>>{}#{}",
                    trait_name, normalized_struct_for_scope, method_name
                ),
                ShahinType::Function(vec![], Box::new(ShahinType::Unknown)),
            );
        }

        // Store the trait implementation (normalize struct name for consistent lookup)
        let normalized_struct_for_impl = Self::normalize_arabic_name(&struct_name);
        self.add_trait_impl(
            trait_name.clone(),
            normalized_struct_for_impl.clone(),
            impl_methods.clone(),
            self.span_of(&stmt.span),
        );

        // Also add trait methods to struct_methods so MIR generator can find them
        // This is needed because trait methods are generated as regular functions
        for (method_name, (param_types, return_type)) in &impl_methods {
            self.add_struct_method(
                &normalized_struct_for_impl,
                method_name,
                param_types.clone(),
                return_type.clone(),
            );
        }

        // WP-L3: like `تنفيذ`, a `تطبيق` method body is a function body; the
        // signature checks above do not analyze it.
        for method in &stmt.methods {
            if let Some(func_stmt) = method.as_any().downcast_ref::<FunctionStatement>() {
                self.analyze_impl_method_body(func_stmt, &normalized_struct_for_impl);
            }
        }

    }

    fn analyze_import_statement(&mut self, stmt: &ImportStatement) {
        let path = &stmt.path.value;

        // Try to resolve the import path
        let import_path = self.resolve_import_path(path);

        if let Some(full_path) = import_path {
            // Check for circular imports
            if self.import_stack.contains(&full_path) {
                self.add_error(
                    "استيراد دائري detected".to_string(),
                    self.span_of(&stmt.path.span),
                    SemanticErrorType::Other("Circular import".to_string()),
                );
                return;
            }

            // Try to read and parse the imported file
            if let Ok(imported_source) = std::fs::read_to_string(&full_path) {
                // Add current path to import stack
                self.import_stack.push(full_path.clone());

                // Prepend stdlib header so imported files have access to stdlib symbols
                let source_with_stdlib = if self.stdlib_header.is_empty() {
                    imported_source.clone()
                } else {
                    format!("{}{}", self.stdlib_header, imported_source)
                };

                // Lex and parse the imported source
                let l = crate::lexer::Lexer::new(&source_with_stdlib);
                let mut import_session = crate::compiler_session::CompilerSession::default();
                let mut p = crate::parser::Parser::new(l, &mut import_session, Default::default());
                let imported_program = p.parse_program();

                // Check for parse errors
                if !p.errors().is_empty() {
                    self.add_error(
                        format!("خطأ في تحليل الملف المستورد: {}", path),
                        self.span_of(&stmt.path.span),
                        SemanticErrorType::Other("Import parse error".to_string()),
                    );
                    self.import_stack.pop();
                    return;
                }

                // Create a new analyzer for the imported file (with stdlib header)
                let mut import_analyzer = SemanticAnalyzer::with_stdlib(self.stdlib_header.clone());
                import_analyzer.import_stack = self.import_stack.clone();
                // D-5 / #85: an import inside the imported file resolves relative
                // to THAT file, not to the process working directory.
                import_analyzer.set_import_base(
                    std::path::Path::new(&full_path)
                        .parent()
                        .map(|p| p.to_path_buf()),
                );
                import_analyzer.analyze(&imported_program);

                // Store imported program for code generation (after analysis)
                self.imported_programs.push(imported_program);

                // The boundary is the file's own declarations, not the prelude it
                // was analyzed on top of (`AO-IMPORT-AUTHORITY-SCOPE-01`).
                let (file_declared, _) = Self::file_declared_names(&imported_source);

                // Copy over the types from the imported module — only symbols the
                // file itself declares (`AO-IMPORT-AUTHORITY-SCOPE-01`).
                import_analyzer.for_each_function(|name, params, ret| {
                    if import_analyzer.public_symbols.contains(name)
                        && file_declared.contains(name)
                        && !self.has_function(name)
                    {
                        self.add_function(name.to_string(), params.to_vec(), ret.clone());

                        // Also add to scope so it can be found during call resolution
                        let func_type =
                            ShahinType::Function(params.to_vec(), Box::new(ret.clone()));

                        let _ = self.current_scope().define(name.to_string(), func_type);
                    }
                });

                // AO-EXTERN-AUTHORITY-ACROSS-IMPORTS-01: a function declared
                // `خارجي` in its own module is still an extern here. Externs are
                // deliberately absent from the function registry (they have no
                // body), so `for_each_function` never sees them and this boundary
                // must be copied explicitly. Without it the module boundary
                // silently removed the `غير_آمن` requirement — measured exit 0
                // for an imported extern call in `.temp/probe57/imp/`.
                //
                // Only the file's OWN externs cross the boundary: the imported
                // source is parsed with the stdlib header prepended, so
                // `import_analyzer.extern_functions` also holds every stdlib
                // prelude extern. Those are shared safe API of the main unit,
                // not this module's surface; copying them would make ANY import
                // silently demand `غير_آمن` for stdlib calls (measured E20004
                // on `نص_ابحث` in `.temp/probe58/main_after_import.sha`).
                let (file_declared, file_externs) = Self::file_declared_names(&imported_source);
                // The parser keeps the source spelling of an identifier while
                // type registries fold the Arabic `ه/ة` forms (`مفرده` ⇄
                // `مفردة`). Type copies compare against the folded set so a
                // `ة`-named enum is not dropped when the boundary spells it
                // with `ه`.
                let file_declared_folded: HashSet<String> = file_declared
                    .iter()
                    .map(|n| Self::normalize_arabic_name(n))
                    .collect();

                let imported_externs: Vec<String> = import_analyzer
                    .extern_functions
                    .iter()
                    .filter(|name| {
                        import_analyzer.public_symbols.contains(*name)
                            && file_externs.contains(*name)
                    })
                    .cloned()
                    .collect();
                for name in imported_externs {
                    self.extern_functions.insert(name.clone());

                    // `analyze_extern_statement` keeps the declared signature in
                    // the global scope; the return type lives in the per-module
                    // fallback map (the import analyzer has no arena).
                    let params = match import_analyzer.scopes[0].get(&name) {
                        Some(ShahinType::UnsafeFunction(params, _)) => params,
                        _ => Vec::new(),
                    };
                    let ret = import_analyzer
                        .function_return_types
                        .get(&name)
                        .cloned()
                        .unwrap_or(ShahinType::Void);

                    self.add_function_return_type(name.clone(), ret.clone());
                    let _ = self
                        .current_scope()
                        .redefine(name, ShahinType::UnsafeFunction(params, Box::new(ret)));
                }

                // Copy function ownership signatures from imported module.
                // `file_declared` is the scope guard: without it the prepended
                // prelude's 128 signatures cross the boundary and authorize the
                // 91 names this build does not implement (AO-IMPORT-AUTHORITY-
                // SCOPE-01 above).
                let import_sigs: Vec<(String, FunctionOwnershipSignature)> = import_analyzer
                    .ownership
                    .function_signatures()
                    .iter()
                    .map(|(n, s)| (n.clone(), s.clone()))
                    .collect();
                for (sig_name, sig) in &import_sigs {
                    if import_analyzer.public_symbols.contains(sig_name)
                        && file_declared.contains(sig_name)
                        && self.ownership.function_signatures().get(sig_name).is_none()
                    {
                        self.ownership.register_function_signature(sig.clone());
                    }
                }

                // Copy structs
                let import_structs = import_analyzer.get_structs_snapshot();
                for (name, fields) in import_structs {
                    if import_analyzer.public_symbols.contains(&name)
                        && file_declared_folded.contains(&name)
                        && !self.has_struct(&name)
                    {
                        self.add_struct(name, fields);
                    }
                }

                // Copy enums
                for (name, variants) in &import_analyzer.pending_enums {
                    if import_analyzer.public_symbols.contains(name)
                        && file_declared_folded.contains(name)
                        && !self.has_enum(name)
                    {
                        self.add_enum(name.clone(), variants.clone());
                    }
                }

                // Copy generic functions
                for (name, params) in &import_analyzer.pending_generic_functions {
                    if import_analyzer.public_symbols.contains(name)
                        && file_declared.contains(name)
                        && !self.has_generic_function(name)
                    {
                        self.add_generic_function(name.clone(), params.clone());
                    }
                }

                // Copy generic structs
                for (name, params) in &import_analyzer.pending_generic_structs {
                    if import_analyzer.public_symbols.contains(name)
                        && file_declared.contains(name)
                        && !self.has_generic_struct(name)
                    {
                        self.add_generic_struct(name.clone(), params.clone());
                    }
                }

                // Copy struct methods (only for public structs declared by the file)
                for (struct_name, methods) in import_analyzer.iter_struct_methods() {
                    if import_analyzer.public_symbols.contains(&struct_name)
                        && file_declared.contains(&struct_name)
                        && !self.has_struct_methods_for_struct(&struct_name)
                    {
                        self.set_struct_methods(&struct_name, methods);
                    }
                }

                // Copy function return types (only for names the file declares)
                for (name, ret_type) in import_analyzer.get_function_return_types_snapshot() {
                    if import_analyzer.public_symbols.contains(&name)
                        && file_declared.contains(&name)
                        && !self.has_function_return_type(&name)
                    {
                        self.add_function_return_type(name, ret_type);
                    }
                }

                // Restore import stack
                self.import_stack.pop();
            } else {
                self.add_error(
                    format!("تعذر قراءة الملف: {}", path),
                    self.span_of(&stmt.path.span),
                    SemanticErrorType::Other("Cannot read file".to_string()),
                );
            }
        } else {
            self.add_error(
                format!("تعذر إيجاد الملف: {}", path),
                self.span_of(&stmt.path.span),
                SemanticErrorType::Other("File not found".to_string()),
            );
        }
    }

    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: is this name declared by the loaded
    /// prelude but not implemented by this build?
    ///
    /// The set is derived from the prelude text and `builtin_registry`, never
    /// hardcoded, so registering a function moves it to the supported half in the
    /// same edit that gives it a lowering and a runtime definition.
    fn is_unsupported_stdlib_name(&mut self, name: &str) -> bool {
        if self.stdlib_unsupported.is_none() {
            self.stdlib_unsupported = Some(crate::stdlib_authority::unsupported_declarations(
                &self.stdlib_header,
            ));
        }
        self.stdlib_unsupported
            .as_ref()
            .map(|set| set.contains(name))
            .unwrap_or(false)
    }

    /// AO-IMPORT-AUTHORITY-SCOPE-01: the names the imported file declares
    /// itself, plus the subset declared `خارجي`.
    ///
    /// The imported source is analyzed with the whole stdlib prelude prepended,
    /// so the sub-analyzer's tables describe the prelude as if it were the
    /// module's own surface: Phase 1 gives every prelude extern an ownership
    /// signature (`pre_register_extern_signature`), `analyze_extern_statement`
    /// marks externs public, and their return types are recorded. Copying those
    /// tables into the main unit handed it authority it never earned — the 91
    /// stdlib names this build does not implement suddenly had a signature, the
    /// missing-signature boundary stopped firing, and the call lowered to a
    /// symbol with no definition (`.temp/probe59/out_before.txt:189`:
    /// `call i8* @w_x646x635_x643x631x631(...)`, exit 0).
    ///
    /// Only what the file itself declares may cross the boundary, which is the
    /// same rule the extern-name copy already follows.
    fn file_declared_names(source: &str) -> (HashSet<String>, HashSet<String>) {
        let lexer = crate::lexer::Lexer::new(source);
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser = crate::parser::Parser::new(lexer, &mut session, Default::default());
        let program = parser.parse_program();

        let mut declared = HashSet::new();
        let mut externs = HashSet::new();
        for stmt in &program.statements {
            let any = stmt.as_any();
            if let Some(s) = any.downcast_ref::<ExternStatement>() {
                declared.insert(s.name.value.clone());
                externs.insert(s.name.value.clone());
            } else if let Some(s) = any.downcast_ref::<FunctionStatement>() {
                declared.insert(s.name.value.clone());
            } else if let Some(s) = any.downcast_ref::<StructStatement>() {
                declared.insert(s.name.value.clone());
            } else if let Some(s) = any.downcast_ref::<EnumStatement>() {
                declared.insert(s.name.value.clone());
            } else if let Some(s) = any.downcast_ref::<TraitStatement>() {
                declared.insert(s.name.value.clone());
            } else if let Some(s) = any.downcast_ref::<TypeAliasStatement>() {
                declared.insert(s.name.value.clone());
            }
        }
        (declared, externs)
    }

    /// Resolve import path to actual file path
    fn resolve_import_path(&self, path: &str) -> Option<String> {
        // SH-UNIFICATION-01: the rules live in one shared routine so the Arena
        // core cannot fork a second path authority. D-5 / #85: when the CLI has
        // supplied the importing file's directory, it is the explicit root and
        // the answer no longer depends on the process working directory.
        crate::import_paths::resolve_import_path_from(path, self.import_base.as_deref())
    }

    /// D-5 / #85: set the explicit import root. The embedded arena receives the
    /// same root so the two engines cannot disagree about where an import lives.
    pub fn set_import_base(&mut self, base: Option<std::path::PathBuf>) {
        self.import_base = base.clone();
        self.arena.set_import_base(base);
    }

    fn analyze_cast_expression(&mut self, expr: &CastExpression) -> ShahinType {
        let left_type = self.analyze_expression(expr.expression.as_ref());
        let target_type = self.string_to_type(&expr.target_type.value);

        if target_type == ShahinType::Unknown {
            self.add_error(
                format!("نوع مجهول للتحويل إليه: '{}'", expr.target_type.value),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
            return ShahinType::Unknown;
        }

        let resolved_left = self.resolve_type(left_type.clone());
        let resolved_target = self.resolve_type(target_type.clone());

        // A non-owning borrow cannot be rebranded as a raw pointer. `مؤشر` is
        // an address value (spec 04_ownership.md §3.6), but it carries no
        // allocator provenance: handing a borrowed address to an ownership API
        // (allocator/free) would let a borrowed allocation be released through
        // the wrong owner. `كـ_غير_آمن` permits representation-level casts; it
        // cannot supply the missing provenance, so this transition stays
        // rejected even inside an unsafe block.
        if matches!(resolved_left, ShahinType::Ref(_, _))
            && matches!(resolved_target, ShahinType::Pointer(_))
        {
            self.add_error(
                "Cannot cast a non-owning reference into a raw pointer: the borrow does not carry allocator provenance"
                    .to_string(),
                self.span_of(&expr.span),
                SemanticErrorType::InvalidOperation,
            );
            return target_type;
        }

        // Basic safety check for safe casts
        if !expr.is_unsafe {
            // Potential checks:
            // - numeric to numeric is usually okay
            // - pointer to same level pointer is okay
            // - int to pointer should be UNSAFE
            match (resolved_left, resolved_target) {
                (ShahinType::Number, ShahinType::Str) => {
                    // Allowed in some languages, but maybe we want it to be a function call?
                    // Let's allow it for now as a "safe" cast if it's a known conversion.
                }
                (ShahinType::Int64, ShahinType::Pointer(_))
                | (ShahinType::Number, ShahinType::Pointer(_)) => {
                    self.add_error(
                        "تحويل العدد إلى مؤشر يجب أن يكون باستخدام 'كـ_غير_آمن'".to_string(),
                        self.span_of(&expr.span),
                        SemanticErrorType::InvalidOperation,
                    );
                }
                _ => {}
            }
        }

        target_type
    }

    fn analyze_impl_statement(&mut self, stmt: &ImplStatement) {
        let struct_name = &stmt.struct_name.value;
        let normalized_struct_name = Self::normalize_arabic_name(struct_name);


        // Add type parameters from the struct to the scope so methods can use them
        // Use the SAME TypeVars from generic_structs to ensure consistency
        let type_params: Vec<(String, ShahinType)> =
            if let Some(tp_info) = self.get_generic_struct(&normalized_struct_name) {
                tp_info
                    .iter()
                    .map(|tp| {
                        (tp.name.clone(), ShahinType::TypeVar(tp.type_var))
                    })
                    .collect()
            } else {
                Vec::new()
            };

        // Now define them in the scope
        for (tp_name, tv) in type_params {
            let _ = self.current_scope().define(tp_name.clone(), tv);
        }

        // Verify the struct exists - use normalized name for lookup
        if let Some(ShahinType::Struct(name, fields)) =
            self.current_scope().get(&normalized_struct_name)
        {

            // Register methods in the current scope
            let mut methods_map = HashMap::new();

            for method in &stmt.methods {
                // Extract method name from the boxed statement
                if let Some(func_stmt) = method.as_any().downcast_ref::<FunctionStatement>() {
                    let method_name = &func_stmt.name.value;

                    // Create function type for the method - extract actual types
                    let param_types: Vec<ShahinType> = func_stmt
                        .parameters
                        .iter()
                        .map(|p| {
                            // Try to get the parameter type if specified
                            if let Some(type_ident) = &p.param_type {
                                self.string_to_type(&type_ident.value)
                            } else {
                                ShahinType::Unknown
                            }
                        })
                        .collect();

                    // Extract return type - this is the key fix!
                    let ret_type = if let Some(ret_type_ident) = &func_stmt.return_type {
                        self.string_to_type(&ret_type_ident.value)
                    } else {
                        // If no return type specified, default to Unknown
                        ShahinType::Unknown
                    };


                    methods_map.insert(method_name.clone(), (param_types, ret_type.clone()));

                    // Register the method (namespaced with struct name)
                    let _ = self.current_scope().define(
                        format!("{}#{}", name, method_name),
                        ShahinType::Function(vec![], Box::new(ret_type)),
                    );
                }
            }
            self.set_struct_methods(&name, methods_map);

            // WP-L3: an impl method body is a function body too. Registering
            // the signature alone left the body outside the front end entirely,
            // so an undefined name or a type error inside it compiled silently
            // and the parameters never entered the ownership namespace.
            for method in &stmt.methods {
                if let Some(func_stmt) = method.as_any().downcast_ref::<FunctionStatement>() {
                    self.analyze_impl_method_body(func_stmt, &name);
                }
            }
        } else {
            self.add_error(
                format!("الهيكل '{}' غير معرّف", struct_name),
                self.span_of(&stmt.struct_name.span),
                SemanticErrorType::UndefinedVariable,
            );
        }
    }

    /// Analyze one `تنفيذ` method body. Mirrors the receiver rule MIR lowering
    /// applies (`lower_impl_method`): a first parameter named `ذات`/`هذا` is the
    /// receiver and is bound under the normalized name `ذات`; every parameter
    /// is caller memory, never a transfer source.
    fn analyze_impl_method_body(&mut self, stmt: &FunctionStatement, struct_name: &str) {
        if stmt.is_async {
            self.add_ownership_error(
                "async methods are not supported until suspension, ownership, and drop semantics are implemented".to_string(),
                error_codes::SEM_UNSUPPORTED_ASYNC,
                self.span_of(&stmt.span),
            );
        }
        self.push_scope();
        self.var_local_id_scopes.push(HashMap::new());

        for type_param in &stmt.type_params {
            let tv = self.new_type_var();
            let _ = self
                .current_scope()
                .define(type_param.name.value.clone(), tv);
        }

        let param_types: Vec<ShahinType> = stmt
            .parameters
            .iter()
            .map(|p| match &p.param_type {
                Some(ty) => self.string_to_type(&ty.value),
                None => self.new_type_var(),
            })
            .collect();

        for (i, param) in stmt.parameters.iter().enumerate() {
            let is_receiver = i == 0 && (param.name.value == "ذات" || param.name.value == "هذا");
            // The receiver's type is the impl target's canonical struct type.
            // The parser carries `&ذات` as the bare marker "&", and resolving
            // that text would bind the receiver to `Ref(Unknown)` — the body
            // could then not read any field of its own struct.
            let p_type = if is_receiver {
                let base = ShahinType::Struct(
                    Self::normalize_arabic_name(struct_name),
                    self.get_struct(struct_name).unwrap_or_default(),
                );
                let annotation = param
                    .param_type
                    .as_ref()
                    .map(|t| t.value.trim())
                    .unwrap_or("");
                if annotation.starts_with("&mut")
                    || annotation.starts_with("&\u{645}\u{62a}\u{62d}\u{631}\u{643}")
                {
                    ShahinType::Ref(Box::new(base), true)
                } else if annotation.starts_with('&') {
                    ShahinType::Ref(Box::new(base), false)
                } else {
                    base
                }
            } else {
                param_types[i].clone()
            };
            let var_name = if is_receiver {
                "ذات".to_string()
            } else {
                param.name.value.clone()
            };
            let _ = self
                .current_scope()
                .define(var_name.clone(), p_type.clone());
            let local_id = self.bind_local_id(&var_name);
            self.byval_param_local_ids.insert(local_id);
            // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): declare parameters (impl method) — عرض فقط (declare_variable_with_type يتجاهل _span). التحويل بربط مباشر من param.name.span
            let node_span = self.span_of(&param.name.span);
            let span = node_span.unwrap_or_else(|| Span::new(0, 0));
            let type_name = if is_receiver {
                struct_name.to_string()
            } else {
                match &p_type {
                    ShahinType::Struct(name, _) => name.clone(),
                    ShahinType::Enum(name, _) => name.clone(),
                    _ => p_type.to_string(),
                }
            };
            self.ownership
                .declare_variable_with_type(local_id, &var_name, false, &type_name, span);
            if self.is_copy_for_move(&p_type) {
                self.ownership.mark_no_drop(local_id);
            }
        }

        let ret_type = match &stmt.return_type {
            Some(ret) => self.string_to_type(&ret.value),
            None => ShahinType::Unknown,
        };

        let old_return = self.current_function_return.clone();
        let old_return_inferred = self.current_return_is_inferred;
        let old_async = self.in_async;
        // #172: on this path the return axis is a declared annotation or
        // `Unknown` (never an inference variable), so the G5 non-terminal-return
        // suppression must stay off inside this body — and an outer inferred
        // function must not leak its flag into a nested declaration.
        self.current_return_is_inferred = false;
        self.current_function_return = Some(ret_type);
        self.in_async = stmt.is_async;

        let overrides_snapshot = self.var_type_overrides.clone();
        let enclosing_unsafe_depth = self.unsafe_depth;
        self.unsafe_depth = 0;
        self.analyze_block_statement(&stmt.body);
        self.unsafe_depth = enclosing_unsafe_depth;
        self.var_type_overrides = overrides_snapshot;

        self.in_async = old_async;
        self.current_function_return = old_return;
        self.current_return_is_inferred = old_return_inferred;
        self.var_local_id_scopes.pop();
        self.pop_scope();
    }

    fn analyze_struct_statement(&mut self, stmt: &StructStatement) {
        let struct_name = stmt.name.value.clone();

        // Module boundary: an imported file's top-level type is importable even
        // without an explicit `عام`. The legacy import copy is gated on
        // `public_symbols`, so leaving non-`عام` structs out made every imported
        // type invisible on this route (the Arena route does not use this gate).
        self.public_symbols
            .insert(Self::normalize_arabic_name(&struct_name));

        // Store type parameters for this struct
        let mut type_params_info = Vec::new();

        // Create a temporary scope to resolve field types that might use type parameters
        self.push_scope();

        for tp in &stmt.type_params {
            let tv = self.new_type_var();
            let var_id = match &tv {
                ShahinType::TypeVar(id) => *id,
                _ => 0,
            };
            let tp_name = tp.name.value.clone();

            let bounds: Vec<String> = tp.bounds.iter().map(|b| b.value.clone()).collect();

            let kind = match &tp.kind {
                crate::ast::TypeParameterKind::Const { ty } => {
                    crate::trait_checker::GenericParamKind::Const {
                        ty: ty
                            .as_ref()
                            .map(|t| t.value.clone())
                            .unwrap_or_else(|| "عدد".to_string()),
                    }
                }
                _ => crate::trait_checker::GenericParamKind::Type,
            };
            type_params_info.push(GenericParamInfo {
                name: tp_name.clone(),
                type_var: var_id,
                bounds: bounds.clone(),
                kind,
            });

            if let ShahinType::TypeVar(id) = &tv {
                self.type_bounds.insert(*id, bounds.clone());
                // I11.0.5 CRITICAL: Write-through to canonical_type_bounds (INV-MD36)
                let canonical_bounds = self
                    .with_arena(|arena| {
                        bounds
                            .iter()
                            .filter_map(|b| arena.symbols.lookup_trait(b))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                self.canonical_type_bounds.insert(*id, canonical_bounds);
            }

            // Define the type parameter in scope so string_to_type can find it
            let _ = self.current_scope().define(tp_name, tv);
        }

        if !type_params_info.is_empty() {
            // Use normalized name to be consistent with lookup in string_to_type
            let normalized = Self::normalize_arabic_name(&struct_name);
            self.add_generic_struct(normalized, type_params_info);
        }

        let mut fields = Vec::new();
        let mut ownership_fields = Vec::new();
        for field in &stmt.fields {
            let field_name = field.name.value.clone();
            let field_type_str = field.field_type.value.clone();
            let field_type = self.string_to_type(&field_type_str);
            fields.push((field_name.clone(), field_type));
            ownership_fields.push((field_name, field_type_str));
        }

        self.pop_scope();

        // Normalize struct name for consistent lookup
        let normalized_struct_name = Self::normalize_arabic_name(&struct_name);
        let normalized_struct_name_for_methods = normalized_struct_name.clone();

        // Register struct fields with the ownership system for field-level tracking
        self.ownership
            .register_struct_type(&normalized_struct_name, ownership_fields);

        // Register the struct type
        // Note: For now, the global 'structs' map will store the generic version
        let _ = self.current_scope().define(
            normalized_struct_name.clone(),
            ShahinType::Struct(normalized_struct_name.clone(), fields.clone()),
        );
        self.add_struct(normalized_struct_name.clone(), fields.clone());

        // Check for custom destructor (method named "حذف")
        if !stmt.methods.is_empty() {
            for method_any in &stmt.methods {
                if let Some(method) = (**method_any).as_any().downcast_ref::<StructMethod>() {
                    let method_name = method.name.value.clone();
                    if method_name == "حذف" || method_name == "drop" {
                        self.register_destructor(&normalized_struct_name, &method_name);
                        break;
                    }
                }
            }
        }

        // Process methods defined inside the struct
        if !stmt.methods.is_empty() {

            // Add type parameters to scope BEFORE processing methods
            // Use the SAME TypeVars from generic_structs to ensure consistency
            let normalized = Self::normalize_arabic_name(&struct_name);
            let tp_info_clone: Option<Vec<GenericParamInfo>> =
                self.get_generic_struct(&normalized).map(|s| s.to_vec());
            if let Some(tp_info) = tp_info_clone {
                for tp in tp_info {
                    let tp_name = tp.name.clone();
                    let tv = tp.type_var;
                    let _ = self
                        .current_scope()
                        .define(tp_name.clone(), ShahinType::TypeVar(tv));
                }
            } else {
                for tp in &stmt.type_params {
                    let tv = self.new_type_var();
                    let tp_name = tp.name.value.clone();
                    let _ = self.current_scope().define(tp_name.clone(), tv);
                }
            }

            let mut methods_map = HashMap::new();

            for method_any in &stmt.methods {
                if let Some(method) = (**method_any).as_any().downcast_ref::<StructMethod>() {
                    let method_name = method.name.value.clone();
                    if method.is_async {
                        self.add_ownership_error(
                            "async struct methods are not supported until suspension, ownership, and drop semantics are implemented".to_string(),
                            error_codes::SEM_UNSUPPORTED_ASYNC,
                            self.span_of(&stmt.span),
                        );
                    }

                    // Build parameter types list (including receiver)
                    let mut param_types = Vec::new();

                    // Add receiver type
                    if let Some(receiver) = &method.receiver {
                        let normalized_name = normalized_struct_name_for_methods.clone();
                        // The receiver is the struct being analysed, so its type is
                        // the struct's OWN type with the fields just collected. A
                        // name-only `Struct(name, [])` interns as a second identity
                        // of the same struct (empty layout), and the backend then
                        // receives a `self` slot its callers cannot fill.
                        let receiver_struct =
                            ShahinType::Struct(normalized_name.clone(), fields.clone());
                        let receiver_type = match receiver {
                            Receiver::SelfValue => receiver_struct,
                            Receiver::SelfRef => ShahinType::Ref(Box::new(receiver_struct), false),
                            Receiver::SelfMutRef => {
                                ShahinType::Ref(Box::new(receiver_struct), true)
                            }
                        };
                        param_types.push(receiver_type);
                    }

                    // Add other parameter types
                    for param in &method.parameters {
                        let param_type = self.string_to_type(
                            &param
                                .param_type
                                .as_ref()
                                .map(|t| t.value.clone())
                                .unwrap_or_default(),
                        );
                        param_types.push(param_type);
                    }

                    // Get return type. An omitted annotation is Void, matching the
                    // free-function pre-registration and `MirFunction`'s committed
                    // return type. `Unknown` here is not "no annotation": it is a
                    // fabricated fact that the gate later reads as a droppable
                    // value, so a void method produced a phantom missing drop.
                    let return_type = match &method.return_type {
                        Some(ret) => self.string_to_type(&ret.value),
                        None => ShahinType::Void,
                    };


                    // Register the method (namespaced with struct name)
                    let method_key =
                        format!("{}#{}", normalized_struct_name_for_methods, method_name);
                    let _ = self.current_scope().define(
                        method_key.clone(),
                        ShahinType::Function(param_types.clone(), Box::new(return_type.clone())),
                    );

                    methods_map.insert(method_name, (param_types.clone(), return_type.clone()));

                    // === FIX: Analyze method body with receiver in scope ===
                    // Push a new scope for the method body
                    self.push_scope();
                    // WP-L1a.3: a method body is its own ownership namespace,
                    // exactly like a free function body (WP-L1a).
                    self.var_local_id_scopes.push(HashMap::new());

                    // Add receiver to scope (either ذات, &ذات, or &mut ذات)
                    // Support multiple Arabic forms: ذات, هذا, أنا, etc.
                    let receiver_var_name = "ذات".to_string();
                    if let Some(receiver) = &method.receiver {
                        // For generic structs, we need to use the fields with type parameters substituted
                        let struct_fields = self
                            .get_struct(&normalized_struct_name_for_methods)
                            .unwrap_or_default();

                        // For generic structs, apply type parameter substitution to field types
                        let mut final_fields = struct_fields;
                        // Clone the generic struct info to avoid borrow issues
                        let generic_info = self
                            .get_generic_struct(&normalized_struct_name_for_methods)
                            .map(|s| s.to_vec());
                        if let Some(tp_info) = generic_info {
                            // Create substitution mapping from type params to their type vars
                            let mut subst = HashMap::new();
                            for tp in &tp_info {
                                {
                                    let id = tp.type_var;
                                    // Check if type param is in scope (was added earlier)
                                    if let Some(in_scope_type) = self.current_scope().get(&tp.name)
                                    {
                                        subst.insert(id, in_scope_type.clone());
                                    }
                                }
                            }
                            // Apply substitution to each field
                            final_fields = final_fields
                                .into_iter()
                                .map(|(n, t)| (n, self.apply_subst(t, &subst)))
                                .collect();
                        }

                        let receiver_type = match receiver {
                            Receiver::SelfValue => ShahinType::Struct(
                                normalized_struct_name_for_methods.clone(),
                                final_fields.clone(),
                            ),
                            Receiver::SelfRef => ShahinType::Ref(
                                Box::new(ShahinType::Struct(
                                    normalized_struct_name_for_methods.clone(),
                                    final_fields.clone(),
                                )),
                                false,
                            ),
                            Receiver::SelfMutRef => ShahinType::Ref(
                                Box::new(ShahinType::Struct(
                                    normalized_struct_name_for_methods.clone(),
                                    final_fields.clone(),
                                )),
                                true,
                            ),
                        };

                        // WP-L1a.3: the receiver is a by-value parameter of the
                        // method body — caller memory, never a transfer source.
                        // Both receiver aliases name this one binding.
                        let receiver_local = self.bind_local_id(&receiver_var_name);
                        self.byval_param_local_ids.insert(receiver_local);
                        if let Some(scope) = self.var_local_id_scopes.last_mut() {
                            scope.insert("هذا".to_string(), receiver_local);
                        }
                        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): declare receiver — عرض فقط (declare_variable_with_type يتجاهل _span). التحويل بربط مباشر من stmt.span
                        let node_span = self.span_of(&stmt.span);
                        let receiver_span = node_span.unwrap_or_else(|| Span::new(0, 0));
                        self.ownership.declare_variable_with_type(
                            receiver_local,
                            &receiver_var_name,
                            false,
                            &normalized_struct_name_for_methods,
                            receiver_span,
                        );
                        if self.is_copy_for_move(&receiver_type) {
                            self.ownership.mark_no_drop(receiver_local);
                        }

                        // Also add struct fields to scope so they can be accessed directly in method body
                        for (field_name, field_type) in &final_fields {
                            let _ = self
                                .current_scope()
                                .define(field_name.clone(), field_type.clone());
                        }

                        // Define both "ذات" and "هذا" as aliases for the receiver
                        let _ = self
                            .current_scope()
                            .define(receiver_var_name.clone(), receiver_type.clone());
                        let _ = self
                            .current_scope()
                            .define("هذا".to_string(), receiver_type);
                    }

                    // Add other parameters to scope
                    for (_i, param) in method.parameters.iter().enumerate() {
                        let param_type = if let Some(ty) = &param.param_type {
                            self.string_to_type(&ty.value)
                        } else {
                            self.new_type_var()
                        };
                        let _ = self
                            .current_scope()
                            .define(param.name.value.clone(), param_type.clone());
                        // WP-L1a.3: the parameter binds in the method body's
                        // own namespace and is caller memory
                        // (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01).
                        let local_id = self.bind_local_id(&param.name.value);
                        self.byval_param_local_ids.insert(local_id);
                        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): declare parameters (struct method) — عرض فقط (declare_variable_with_type يتجاهل _span). التحويل بربط مباشر من param.name.span
                        let node_span = self.span_of(&param.name.span);
                        let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                        let param_type_name = match &param_type {
                            ShahinType::Struct(name, _) => name.clone(),
                            ShahinType::Enum(name, _) => name.clone(),
                            _ => param_type.to_string(),
                        };
                        self.ownership.declare_variable_with_type(
                            local_id,
                            &param.name.value,
                            false,
                            &param_type_name,
                            span,
                        );
                        if self.is_copy_for_move(&param_type) {
                            self.ownership.mark_no_drop(local_id);
                        }
                    }

                    // Track return type for the method
                    let old_return = self.current_function_return.clone();
                    let old_return_inferred = self.current_return_is_inferred;
                    self.current_return_is_inferred = false;
                    self.current_function_return = Some(return_type.clone());

                    // Analyze the method body
                    self.analyze_block_statement(&method.body);

                    // Restore return type and pop scope
                    self.current_function_return = old_return;
                    self.current_return_is_inferred = old_return_inferred;
                    self.var_local_id_scopes.pop();
                    self.pop_scope();
                    // === END FIX ===
                }
            }

            self.set_struct_methods(&normalized_struct_name_for_methods, methods_map);
        }
    }

    fn analyze_enum_statement(&mut self, stmt: &EnumStatement) {
        let enum_name = stmt.name.value.clone();

        // Process type parameters
        let mut type_params_info = Vec::new();
        self.push_scope(); // Scope for type parameters during variant analysis

        for tp in &stmt.type_params {
            let tv = self.new_type_var();
            let var_id = match &tv {
                ShahinType::TypeVar(id) => *id,
                _ => 0,
            };
            let tp_name = tp.name.value.clone();

            // Extract bounds
            let bounds: Vec<String> = tp.bounds.iter().map(|id| id.value.clone()).collect();

            let kind = match &tp.kind {
                crate::ast::TypeParameterKind::Const { ty } => {
                    crate::trait_checker::GenericParamKind::Const {
                        ty: ty
                            .as_ref()
                            .map(|t| t.value.clone())
                            .unwrap_or_else(|| "عدد".to_string()),
                    }
                }
                _ => crate::trait_checker::GenericParamKind::Type,
            };
            type_params_info.push(GenericParamInfo {
                name: tp_name.clone(),
                type_var: var_id,
                bounds,
                kind,
            });
            let _ = self.current_scope().define(tp_name, tv);
        }

        if !type_params_info.is_empty() {
            self.add_generic_enum(enum_name.clone(), type_params_info);
        }

        let mut variant_infos = Vec::new();
        let mut next_discriminant: i64 = 0;
        let mut used_discriminants: std::collections::HashSet<i64> =
            std::collections::HashSet::new();

        for variant in &stmt.variants {
            let variant_name = variant.name.value.clone();
            let mut fields = Vec::new();

            for field in &variant.fields {
                let f_name = Some(field.name.value.clone());
                let f_type = self.string_to_type(&field.field_type.value);
                fields.push((f_name, f_type));
            }

            let discriminant = if let Some(ref explicit_expr) = variant.discriminant {
                let explicit: i64 = if let Some(int_lit) =
                    (**explicit_expr).as_any().downcast_ref::<IntegerLiteral>()
                {
                    int_lit.value
                } else {
                    0
                };
                if used_discriminants.contains(&explicit) {
                    // D-3 / M3 (#153): the variant identifier is a real source
                    // node; resolve its position instead of the old fabricated
                    // `Some(Span::new(0, 0))` placeholder (present in HEAD). With
                    // no span source the position stays honestly absent.
                    let variant_span = self.span_of(&variant.name.span);
                    self.add_error(
                        format!(
                            "قيمة مكررة '{}' لمتغير التعداد '{}' في تعداد '{}'",
                            explicit, variant_name, enum_name
                        ),
                        variant_span,
                        SemanticErrorType::Other("Duplicate discriminant".to_string()),
                    );
                }
                used_discriminants.insert(explicit);
                next_discriminant = explicit + 1;
                explicit
            } else {
                let implicit = next_discriminant;
                if used_discriminants.contains(&implicit) {
                    // D-3 / M3 (#153): real variant-identifier position, not the
                    // old fabricated `Some(Span::new(0, 0))`; absent stays absent.
                    let variant_span = self.span_of(&variant.name.span);
                    self.add_error(
                        format!("تضارب في القيمة المميزة '{}' لمتغير التعداد '{}' في تعداد '{}' - القيمة محجوزة بواسطة متغير آخر بقيمة صريحة", implicit, variant_name, enum_name),
                        variant_span,
                        SemanticErrorType::Other("Conflicting discriminant".to_string()),
                    );
                }
                // Implicit values reserve their slot too: a later explicit value
                // that reuses it (`أول، ثاني = 0`) was silently accepted before.
                used_discriminants.insert(implicit);
                next_discriminant += 1;
                implicit
            };

            variant_infos.push(EnumVariantInfo {
                name: variant_name,
                fields,
                discriminant,
            });
        }

        self.pop_scope();

        let normalized_enum_name = Self::normalize_arabic_name(&enum_name);

        // Register the enum type
        let enum_type = ShahinType::Enum(normalized_enum_name.clone(), variant_infos.clone());
        let _ = self
            .current_scope()
            .define(normalized_enum_name.clone(), enum_type);

        // Also keep a mapping for type resolution
        self.add_enum(normalized_enum_name.clone(), variant_infos.clone());

        // Track public symbols for import visibility. Same boundary rule as
        // structs: a top-level type declared by the file crosses the import
        // boundary even without `عام` (parser never sets it on enums).
        self.public_symbols.insert(normalized_enum_name);
    }

    fn analyze_const_statement(&mut self, stmt: &ConstStatement) {
        // #176: a constant is a binding, not an unknown name. Reuse the exact
        // declaration path (`متغير` semantics: value analysis, move state,
        // ownership declaration, scope registration) while carrying the
        // constant's own annotation/value/span.
        let as_var = VarStatement {
            token: stmt.token.clone(),
            name: stmt.name.clone(),
            var_type: stmt.const_type.clone(),
            value: stmt.value.clone(),
            span: stmt.span.clone(),
        };
        self.analyze_var_statement(&as_var);
    }

    fn analyze_var_statement(&mut self, stmt: &VarStatement) {
        let var_name = stmt.name.value.clone();

        // Resolve explicit type if provided
        let explicit_type = stmt
            .var_type
            .as_ref()
            .map(|t| self.string_to_type(&t.value));
        if explicit_type
            .as_ref()
            .map_or(false, ShahinType::has_unknown_collection_param)
        {
            // P2/S1 fail-closed: an unresolved element/key/value type in a
            // collection annotation is a hard error, never a silent Move.
            self.add_error(
                format!(
                    "نوع عنصر المجموعة في المتغير '{}' غير معروف أو غير مدعوم",
                    var_name
                ),
                self.span_of(&stmt.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        // Infer type from value
        let mut inferred_type = if let Some(value) = &stmt.value {
            // The front end's map tracks one entry per local, so its transfer
            // door is a bare identifier. The shared source predicate answers
            // the value-read half exactly as the canonical carrier does
            // (WP-L1b): `&x`, an indexed read and an array-field read are
            // never recorded as transfers here either.
            let source_is_value_read =
                crate::transfer_source::classify_value_read_source(value.as_ref(), None, None)
                    .is_some();
            // Check if value is an identifier (for move semantics)
            if let Some(ident) = value.as_any().downcast_ref::<Identifier>() {
                let ident_name = &ident.value;
                // Get the type first
                let value_type = self.analyze_expression(value.as_ref());
                let resolved = self.resolve_type(value_type.clone());

                // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): Move unless the
                // type is Copy (primitive, or a marked all-Copy struct).
                // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: a parameter source is
                // caller memory, so the destination gets a duplicate instead.
                if !source_is_value_read
                    && !self.is_copy_for_move(&resolved)
                    && !self.is_byval_param(ident_name)
                {
                    // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): نقل تصريح — حكم (Err⟷يوسم moved؛ MWB مكتوم). التحويل بربط مباشر من stmt.span
                    let node_span = self.span_of(&stmt.span);
                    let span = node_span.unwrap_or_else(|| Span::new(0, 0)); // ← sentinel صادق إذا غاب المدير
                    let local_id = self.get_or_create_local_id(ident_name);
                    let moved_id = self.get_or_create_local_id("__assigned__");
                    // A declaration is the same transfer host as `=`, so it runs
                    // the same transfer state machine. Move-while-borrowed is
                    // not surfaced here: the legacy front-end NLL has neither
                    // real source positions nor the later uses of the holder,
                    // so it cannot prove a borrow has ended and rejected legal
                    // `move after last use` (golden ownership/mut_borrow_move).
                    // The canonical authority is the MIR/NLL channel (E40001).
                    if let Err(e) = self.ownership.move_variable(
                        local_id,
                        moved_id,
                        crate::ownership::Location::from_span(&span),
                    ) {
                        if !matches!(
                            e,
                            crate::ownership::OwnershipError::MoveWhileBorrowed { .. }
                        ) {
                            self.add_ownership_error(
                                e.to_string(),
                                error_codes::OWN_CANNOT_MOVE,
                                Self::ownership_error_span(&e),
                            );
                        }
                    }
                }

                value_type
            } else if let Some(field_access) = value.as_any().downcast_ref::<FieldAccess>() {
                let value_type = self.analyze_expression(value.as_ref());
                let resolved = self.resolve_type(value_type.clone());
                // AO-LEGACY-PARTIAL-MOVE-01: `متغير م = ص.حقل` moves the field
                // out of `ص` when the field is not Copy; record a partial move
                // so a later whole-struct use of `ص` is refused.
                if !self.is_copy_for_move(&resolved) {
                    if let Some(obj_ident) = field_access.object.as_any().downcast_ref::<Identifier>() {
                        let struct_local = self.get_or_create_local_id(&obj_ident.value);
                        self.ownership.register_partial_move(
                            struct_local,
                            &field_access.field.value,
                            self.span_of(&stmt.span).unwrap_or_else(|| Span::new(0, 0)),
                        );
                    }
                }
                value_type
            } else {
                self.analyze_expression(value.as_ref())
            }
        } else {
            self.new_type_var()
        };

        // AO-LEGACY-REBORROW-FALSE-REJECT-01: a reference initializer's borrow is
        // held by the variable being declared. Taking the id here (later than the
        // value analysis, earlier than any other expression) keeps a stale borrow
        // from an earlier statement out of this declaration.
        let pending_borrow = self.last_reference_borrow.take();
        let declares_reference = stmt
            .value
            .as_ref()
            .map(|v| v.as_any().downcast_ref::<ReferenceExpression>().is_some())
            .unwrap_or(false);

        // Determine final type
        if stmt.value.is_some()
            && matches!(self.resolve_type(inferred_type.clone()), ShahinType::Void)
        {
            self.add_error(
                format!(
                    "لا يمكن تهيئة المتغير '{}' بنتيجة تعبير لا يُرجع قيمة (فارغ)",
                    var_name
                ),
                self.span_of(&stmt.span),
                SemanticErrorType::TypeMismatch,
            );
        }
        // Array-new adopting element type (P1/T5): when an initializer is a
        // `مصفوفة_ج herself` call (or an array literal containing one) bound to a
        // variable with an explicit array type, adopt the declared element type.
        if let Some(explicit) = &explicit_type {
            if matches!(explicit, ShahinType::Array(_, _))
                && matches!(inferred_type, ShahinType::Array(_, _))
            {
                if let Some(value) = &stmt.value {
                    if Self::contains_array_new_call(value.as_ref()) {
                        inferred_type = explicit.clone();
                    }
                }
            }
        }

        let var_type = if let Some(explicit) = explicit_type {
            if !self.unify(explicit.clone(), inferred_type.clone(), None) {
                self.add_error(
                    format!(
                        "نوع المتغير المذكور '{}' لا يتطابق مع نوع القيمة المسندة '{}'",
                        explicit, inferred_type
                    ),
                    self.span_of(&stmt.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
            explicit
        } else {
            inferred_type
        };

        // Register ownership signature for closure variables
        if let Some(value) = &stmt.value {
            if value.as_any().downcast_ref::<ClosureLiteral>().is_some() {
                if let ShahinType::Function(params, _) = &var_type {
                    let mut sig = FunctionOwnershipSignature::new(var_name.clone());
                    for p in params {
                        // For closure parameters, default to Copy ownership since they're typically primitives
                        let ownership = match p {
                            ShahinType::Unknown => ParamOwnership::Copy,
                            _ => Self::derive_param_ownership_from_str(&p.to_string()),
                        };
                        sig.add_param(ownership);
                    }
                    self.ownership.register_function_signature(sig);
                }
            }
        }

        // Call ownership system - declare variable with type info
        // All متغير declarations are mutable by default in Shahin
        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): موضع عقدة التصريح الحقيقية.
        let node_span = self.span_of(&stmt.span);
        let span = node_span.unwrap_or_else(|| Span::new(0, 0));
        let local_id = self.bind_local_id(&var_name);
        // Extract simple type name for ownership system (e.g., "نوع_توقيع" instead of "هيكل نوع_توقيع { ... }")
        let type_name = match &var_type {
            ShahinType::Struct(name, _) => name.clone(),
            ShahinType::Enum(name, _) => name.clone(),
            _ => var_type.to_string(),
        };
        self.ownership
            .declare_variable_with_type(local_id, &var_name, true, &type_name, span);
        // `متغير ب = &متحرك س` / `متغير ب = &س`: `ب` is the holder of the borrow
        // just created. With the holder attached, this borrow's NLL end is the
        // holder's last use (a legal reborrow after that point is accepted; a
        // stale use of the holder revives it and is judged at scope exit).
        if declares_reference {
            if let Some(borrow_id) = pending_borrow {
                self.ownership.set_borrow_holder(borrow_id, local_id);
            }
        }
        // A local needs drop tracking exactly when its type is not Copy — the
        // same rule the canonical type properties use (`is_copy` and `is_drop`
        // are one derivation, spec §3.3/§3.6). `is_primitive()` was the old test
        // and it counts `نص` as primitive, which would have freed a heap string
        // from the ownership bookkeeping.
        if self.is_copy_for_move(&var_type) {
            self.ownership.mark_no_drop(local_id);
        }

        if let Err(e) = self.current_scope().define(var_name, var_type.clone()) {
            self.add_error(
                e,
                self.span_of(&stmt.span),
                SemanticErrorType::AlreadyDefined,
            );
        }
    }

    fn analyze_expression_statement(&mut self, stmt: &ExpressionStatement) {
        if let Some(expr) = &stmt.expression {
            self.analyze_expression(expr.as_ref());
        }
    }

    fn analyze_return_statement(&mut self, stmt: &ReturnStatement) {
        let mut return_type = if let Some(value) = &stmt.return_value {
            if let Some(ident) = value.as_any().downcast_ref::<Identifier>() {
                if self.current_scope().contains(&ident.value) {
                    self.current_scope()
                        .set_escape_status(&ident.value, EscapeStatus::Escapes);
                }
            }

            // Check if returning a reference to a local variable
            // Only check if the return value is actually a reference type
            // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): موضع عقدة الإرجاع الحقيقية.
            let node_span = self.span_of(&stmt.span);
            let return_span = node_span.unwrap_or_else(|| Span::new(0, 0));
            if let Some(expected) = &self.current_function_return {
                let resolved_expected = self.resolve_type((*expected).clone());
                if matches!(resolved_expected, ShahinType::Ref(_, _)) {
                    // The function is supposed to return a reference — validate it
                    let return_errors = self.ownership.validate_return_references(&return_span);
                    for err in return_errors {
                        self.add_ownership_error(
                            err.to_string(),
                            error_codes::OWN_CANNOT_BORROW,
                            Self::ownership_error_span(&err),
                        );
                    }
                }
            }

            self.analyze_expression(value.as_ref())
        } else {
            ShahinType::Void
        };

        // Check return type matches function
        // #172 (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01 / G5): a non-terminal
        // bare return does not contribute to the inferred result type (the
        // frozen G5 terminal-return rule). The value expression was still
        // analysed above; only the return-type unification is skipped.
        //
        // #172 hardening: this suppression is legal ONLY on the inference axis
        // of an unannotated function. `current_return_is_inferred` is false for
        // a declared return type, a Void body, a method body and a trait-default
        // body, so a non-terminal `ارجع "نص";` inside `-> عدد` is still rejected
        // (measured witness: tests/a_owner_type_soundness_2026_11_09.rs).
        if self.suppress_return_type_check && self.current_return_is_inferred {
            return;
        }
        // Array-new adopting element type (P1/T5): adopt the declared return
        // type's element type when returning a `مصفوفة_ج herself` call.
        if let Some(value) = &stmt.return_value {
            if let Some(expected) = &self.current_function_return {
                let expected = (*expected).clone();
                if matches!(expected, ShahinType::Array(_, _))
                    && Self::contains_array_new_call(value.as_ref())
                {
                    return_type = expected;
                }
            }
        }

        if let Some(expected) = &self.current_function_return {
            let expected_inner = (*expected).clone();

            if !self.unify(expected_inner.clone(), return_type.clone(), None) {
                let resolved_ret = self.resolve_type(return_type);
                let resolved_expected = self.resolve_type(expected_inner);
                self.add_error(
                    format!(
                        "نوع الإرجاع '{}' لا يتطابق مع نوع الدالة المذكور '{}'",
                        resolved_ret, resolved_expected
                    ),
                    self.span_of(&stmt.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }
    }

    fn analyze_break_statement(&mut self, stmt: &BreakStatement) {
        if !self.in_loop {
            self.add_error(
                "'اكسر' خارج الحلقة".to_string(),
                self.span_of(&stmt.span),
                SemanticErrorType::InvalidBreak,
            );
        }
    }

    fn analyze_continue_statement(&mut self, stmt: &ContinueStatement) {
        if !self.in_loop {
            self.add_error(
                "'أكمل' خارج الحلقة".to_string(),
                self.span_of(&stmt.span),
                SemanticErrorType::InvalidContinue,
            );
        }
    }

    fn analyze_switch_statement(&mut self, stmt: &SwitchStatement) {
        let disc_type = self.analyze_expression(stmt.discriminant.as_ref());
        let mut seen_values = Vec::new();
        for arm in &stmt.arms {
            let arm_type = self.analyze_expression(arm.value.as_ref());
            if disc_type != arm_type {
                self.add_error(
                    format!(
                        "نوع قيمة الحالة '{}' لا يتطابق مع نوع المحدد '{}'",
                        arm_type, disc_type
                    ),
                    self.span_of(&arm.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
            if let Some(int_lit) = arm.value.as_ref().as_any().downcast_ref::<IntegerLiteral>() {
                if seen_values.contains(&int_lit.value) {
                    self.add_error(
                        format!("قيمة مكررة '{}' في جملة اختر", int_lit.value),
                        self.span_of(&arm.span),
                        SemanticErrorType::DuplicateCase,
                    );
                }
                seen_values.push(int_lit.value);
            }
            self.push_scope();
            self.analyze_statement(&arm.body);
            let dangling = self.ownership.check_dangling_on_scope_exit();
            for (var_name, borrow_location) in dangling {
                self.add_ownership_error(
                    format!("مؤشر معلق: '{}' يخرج من النطاق في ذراع اختر", var_name),
                    error_codes::OWN_CANNOT_BORROW,
                    Some(borrow_location),
                );
            }
            self.pop_scope();
        }
        if let Some(default) = &stmt.default {
            self.push_scope();
            for s in &default.statements {
                self.analyze_statement(s.as_ref());
            }
            let dangling = self.ownership.check_dangling_on_scope_exit();
            for (var_name, borrow_location) in dangling {
                self.add_ownership_error(
                    format!("مؤشر معلق: '{}' يخرج من النطاق في افتراضي اختر", var_name),
                    error_codes::OWN_CANNOT_BORROW,
                    Some(borrow_location),
                );
            }
            self.pop_scope();
        }
    }

    fn analyze_print_statement(&mut self, stmt: &PrintStatement) {
        let printed_type = self.analyze_expression(stmt.expression.as_ref());
        let printed = self.resolve_type(printed_type);
        if let ShahinType::Struct(struct_name, _) = &printed {
            let normalized_struct = Self::normalize_arabic_name(struct_name);
            if !self.has_trait_impl("قابل_للطباعة", &normalized_struct) {
                self.add_error(
                    format!(
                        "النوع '{}' لا يطبق السمة 'قابل_للطباعة' المطلوبة للطباعة",
                        struct_name
                    ),
                    self.span_of(&stmt.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }
        if matches!(printed, ShahinType::Void) {
            self.add_error(
                "لا يمكن طباعة تعبير لا يُرجع قيمة (فارغ)".to_string(),
                self.span_of(&stmt.span),
                SemanticErrorType::TypeMismatch,
            );
        }
    }

    fn analyze_input_statement(&mut self, stmt: &InputStatement) {
        let var_name = stmt.variable.value.clone();
        if self.current_scope().get(&var_name).is_none() {
            self.add_error(
                format!("المتغير '{}' غير معرّف للإدخال", var_name),
                self.span_of(&stmt.variable.span),
                SemanticErrorType::UndefinedVariable,
            );
        }
    }

    /// True when this function body (at its own level) contains a `رجع <قيمة>`.
    /// An unannotated function that never returns a value is `فارغ`; treating it
    /// as a fresh type variable would let a call result masquerade as any type
    /// (`تأخذ(فراغ())`), so the caller-side Void checks would never fire.
    fn function_returns_a_value(body: &BlockStatement) -> bool {
        body.statements
            .iter()
            .any(|statement| Self::statement_returns_a_value(statement.as_ref()))
    }

    fn statement_returns_a_value(statement: &dyn Statement) -> bool {
        let any = statement.as_any();
        if let Some(ret) = any.downcast_ref::<ReturnStatement>() {
            return ret.return_value.is_some();
        }
        if let Some(block) = any.downcast_ref::<BlockStatement>() {
            return Self::function_returns_a_value(block);
        }
        if let Some(block) = any.downcast_ref::<UnsafeBlockStatement>() {
            return Self::function_returns_a_value(&block.body);
        }
        if let Some(for_stmt) = any.downcast_ref::<ForStatement>() {
            return Self::function_returns_a_value(&for_stmt.body);
        }
        if let Some(cfor_stmt) = any.downcast_ref::<CForStatement>() {
            return Self::function_returns_a_value(&cfor_stmt.body);
        }
        if let Some(switch_stmt) = any.downcast_ref::<SwitchStatement>() {
            return switch_stmt
                .arms
                .iter()
                .any(|arm| Self::function_returns_a_value(&arm.body))
                || switch_stmt
                    .default
                    .as_ref()
                    .is_some_and(Self::function_returns_a_value);
        }
        if let Some(expr_stmt) = any.downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &expr_stmt.expression {
                return Self::expression_returns_a_value(expr.as_ref());
            }
        }
        false
    }

    fn expression_returns_a_value(expression: &dyn Expression) -> bool {
        let any = expression.as_any();
        if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            return Self::function_returns_a_value(&if_expr.consequence)
                || if_expr
                    .alternative
                    .as_ref()
                    .is_some_and(|alt| Self::statement_returns_a_value(alt.as_ref()));
        }
        if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            return Self::function_returns_a_value(&while_expr.body);
        }
        if let Some(repeat_expr) = any.downcast_ref::<RepeatExpression>() {
            return Self::function_returns_a_value(&repeat_expr.body);
        }
        if let Some(loop_expr) = any.downcast_ref::<LoopExpression>() {
            return Self::function_returns_a_value(&loop_expr.body);
        }
        if let Some(iflet) = any.downcast_ref::<IfLetExpression>() {
            return Self::function_returns_a_value(&iflet.consequence)
                || iflet
                    .alternative
                    .as_ref()
                    .is_some_and(|alt| Self::statement_returns_a_value(alt.as_ref()));
        }
        if let Some(whilelet) = any.downcast_ref::<WhileLetExpression>() {
            return Self::function_returns_a_value(&whilelet.body);
        }
        if let Some(block_expr) = any.downcast_ref::<BlockExpression>() {
            return Self::function_returns_a_value(&block_expr.block);
        }
        if let Some(try_catch) = any.downcast_ref::<TryCatchExpression>() {
            return Self::function_returns_a_value(&try_catch.try_block)
                || Self::function_returns_a_value(&try_catch.catch_block);
        }
        if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
            return match_expr
                .arms
                .iter()
                .any(|arm| Self::expression_returns_a_value(arm.consequence.as_ref()));
        }
        if let Some(conditional) = any.downcast_ref::<ConditionalExpression>() {
            return conditional
                .branches
                .iter()
                .any(|branch| Self::expression_returns_a_value(branch.consequence.as_ref()))
                || conditional
                    .default
                    .as_ref()
                    .is_some_and(|def| Self::expression_returns_a_value(def.as_ref()));
        }
        false
    }

    fn analyze_function_statement(&mut self, stmt: &FunctionStatement) {
        if stmt.is_async {
            self.add_ownership_error(
                "async functions are not supported until suspension, ownership, and drop semantics are implemented".to_string(),
                error_codes::SEM_UNSUPPORTED_ASYNC,
                self.span_of(&stmt.span),
            );
        }
        let func_name = stmt.name.value.clone();

        if stmt.is_public {
            self.public_symbols.insert(func_name.clone());
        }

        // Process generic type parameters - create TypeVars for each type parameter
        let mut type_params_info = Vec::new();
        for type_param in &stmt.type_params {
            let param_name = type_param.name.value.clone();
            let type_var = self.new_type_var();

            // Extract bounds
            let bounds: Vec<String> = type_param
                .bounds
                .iter()
                .map(|id| id.value.clone())
                .collect();

            if let ShahinType::TypeVar(id) = &type_var {
                self.type_bounds.insert(*id, bounds.clone());
                // I11.0.5 CRITICAL: Write-through to canonical_type_bounds (INV-MD36)
                let canonical_bounds = self
                    .with_arena(|arena| {
                        bounds
                            .iter()
                            .filter_map(|b| arena.symbols.lookup_trait(b))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                self.canonical_type_bounds.insert(*id, canonical_bounds);
            }

            let kind = match &type_param.kind {
                crate::ast::TypeParameterKind::Const { ty } => {
                    crate::trait_checker::GenericParamKind::Const {
                        ty: ty
                            .as_ref()
                            .map(|t| t.value.clone())
                            .unwrap_or_else(|| "عدد".to_string()),
                    }
                }
                _ => crate::trait_checker::GenericParamKind::Type,
            };
            type_params_info.push(GenericParamInfo {
                name: param_name.clone(),
                type_var: match &type_var {
                    ShahinType::TypeVar(id) => *id,
                    _ => 0,
                },
                bounds,
                kind,
            });
        }

        if !type_params_info.is_empty() {
            self.add_generic_function(func_name.clone(), type_params_info.clone());
        }

        // --- NEW: Push scope early so signature can use type parameters ---
        self.push_scope();
        for tp_info in &type_params_info {
            let _ = self
                .current_scope()
                .define(tp_info.name.clone(), ShahinType::TypeVar(tp_info.type_var));
        }

        // Define function type with parameters and return type
        let param_types: Vec<ShahinType> = stmt
            .parameters
            .iter()
            .map(|p| {
                if let Some(ty_ident) = &p.param_type {
                    self.string_to_type(&ty_ident.value)
                } else {
                    self.new_type_var()
                }
            })
            .collect();

        let parent_scope_index = self.scopes.len().saturating_sub(2);
        let pre_registered_return_type = self
            .scopes
            .get(parent_scope_index)
            .and_then(|scope| scope.get(&func_name))
            .and_then(|signature| match signature {
                ShahinType::Function(_, ret) => Some(*ret),
                _ => None,
            });

        let ret_type = if let Some(ret_ident) = &stmt.return_type {
            self.string_to_type(&ret_ident.value)
        } else if self.pre_registered_functions.contains(&func_name) {
            // Reuse the exact TypeVar installed in pass 0. A fresh TypeVar
            // here would disconnect forward calls from the function body.
            pre_registered_return_type.unwrap_or_else(|| {
                if Self::function_returns_a_value(&stmt.body) {
                    self.new_type_var()
                } else {
                    ShahinType::Void
                }
            })
        } else if Self::function_returns_a_value(&stmt.body) {
            // Nested/unregistered functions still infer from their own body.
            self.new_type_var()
        } else {
            // No annotation and no value return: the function is `فارغ`.
            ShahinType::Void
        };

        let func_type = ShahinType::Function(param_types.clone(), Box::new(ret_type.clone()));

        // Add to defined functions for later validation
        self.add_function(func_name.clone(), param_types.clone(), ret_type.clone());

        // Define in PARENT scope
        let scope_depth = self.scopes.len();
        if scope_depth >= 2 {
            let parent_contains = self.scopes[scope_depth - 2].contains(&func_name);
            if parent_contains {
                if self.pre_registered_functions.contains(&func_name) {
                    // Pass-0 stub exists — upgrade it to the real signature and
                    // continue analyzing the body (do NOT skip or error).
                    self.pre_registered_functions.remove(&func_name);
                    self.scopes[scope_depth - 2].redefine(func_name.clone(), func_type.clone());
                } else {
                    // Genuine duplicate definition
                    self.add_error(
                        format!("الدالة '{}' معرّفة مسبقاً", func_name),
                        self.span_of(&stmt.name.span),
                        SemanticErrorType::AlreadyDefined,
                    );
                    self.pop_scope();
                    return;
                }
            } else {
                if let Err(e) =
                    self.scopes[scope_depth - 2].define(func_name.clone(), func_type.clone())
                {
                    self.add_error(
                        e,
                        self.span_of(&stmt.name.span),
                        SemanticErrorType::AlreadyDefined,
                    );
                    self.pop_scope();
                    return;
                }
            }
        }


        // Keep track of expected return type for return statements
        let old_return = self.current_function_return.clone();
        let old_return_inferred = self.current_return_is_inferred;
        let old_async = self.in_async;
        // Preserve the inference variable so its unified result can be
        // committed to the shared function registry after body analysis.
        let declared_return_type = ret_type.clone();
        // #172: this body's return axis is an inference variable only for an
        // UNANNOTATED free function that returns a value. `-> عدد` stays strict
        // and a Void body stays strict, so the G5 terminal-return suppression
        // can never hide a real type conflict behind a declared return type.
        self.current_return_is_inferred =
            stmt.return_type.is_none() && matches!(ret_type, ShahinType::TypeVar(_));
        self.current_function_return = Some(ret_type);
        self.in_async = stmt.is_async;

        // Scope was already pushed above

        // Add parameters to scope and register with ownership system
        // A function body is its own ownership namespace: without it a callee
        // parameter reuses the caller's moved same-named local (E30003).
        self.var_local_id_scopes.push(HashMap::new());
        for (i, param) in stmt.parameters.iter().enumerate() {
            let p_type = param_types[i].clone();
            let _ = self
                .current_scope()
                .define(param.name.value.clone(), p_type.clone());
            let local_id = self.bind_local_id(&param.name.value);
            // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: this binding is caller memory.
            self.byval_param_local_ids.insert(local_id);
            // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): declare parameters — عرض فقط (declare_variable_with_type يتجاهل _span). التحويل بربط مباشر من param.name.span
            let node_span = self.span_of(&param.name.span);
            let span = node_span.unwrap_or_else(|| Span::new(0, 0));
            let is_mutable = false; // function parameters are immutable by default
                                    // Extract simple type name for ownership system
            let param_type_name = match &p_type {
                ShahinType::Struct(name, _) => name.clone(),
                ShahinType::Enum(name, _) => name.clone(),
                _ => p_type.to_string(),
            };
            self.ownership.declare_variable_with_type(
                local_id,
                &param.name.value,
                is_mutable,
                &param_type_name,
                span,
            );
            if self.is_copy_for_move(&p_type) {
                self.ownership.mark_no_drop(local_id);
            }
        }

        // Analyze function body
        let overrides_snapshot = self.var_type_overrides.clone();
        // Unsafe blocks authorize operations in the current execution body only.
        // A nested function is invoked later, so it must not inherit the lexical
        // unsafe permission of the place where it was declared.
        let enclosing_unsafe_depth = self.unsafe_depth;
        self.unsafe_depth = 0;
        self.analyze_block_statement(&stmt.body);
        self.unsafe_depth = enclosing_unsafe_depth;
        self.var_type_overrides = overrides_snapshot;

        // The signature was pre-registered before body analysis so forward
        // calls could resolve its name. For an inferred return, that first
        // registration contains a TypeVar; commit its unified concrete type
        // now so downstream MIR lowering and later calls observe the same ABI.
        let resolved_return_type = self.resolve_type(declared_return_type);
        self.add_function(
            func_name.clone(),
            param_types.clone(),
            resolved_return_type.clone(),
        );
        self.add_function_return_type(func_name.clone(), resolved_return_type);

        self.pop_scope();
        self.var_local_id_scopes.pop();
        self.current_function_return = old_return;
        self.current_return_is_inferred = old_return_inferred;
        self.in_async = old_async;
    }

    fn analyze_extern_statement(&mut self, stmt: &ExternStatement) {
        let func_name = stmt.name.value.clone();

        // Extern functions are always public (stdlib API)
        self.public_symbols.insert(func_name.clone());

        let param_types: Vec<ShahinType> = stmt
            .parameter_types
            .iter()
            .map(|id| self.string_to_type(&id.value))
            .collect();

        let ret_type = if let Some(ref rt) = stmt.return_type {
            self.string_to_type(&rt.value)
        } else {
            ShahinType::Void
        };

        // F1 (1.2): C-bound externs accept only the closed C ABI type set.
        // The raw annotation spelling is authoritative: `مؤشر<...>` is rejected
        // even though it resolves to a pointer type.
        let is_c_bound = stmt.c_symbol.is_some();
        if is_c_bound {
            let span = self.span_of(&stmt.span);
            for (i, annotation) in stmt.parameter_types.iter().enumerate() {
                if !Self::is_c_abi_param_annotation(&annotation.value)
                    || !param_types
                        .get(i)
                        .map_or(false, Self::is_c_abi_param_type)
                {
                    self.add_ownership_error(
                        format!(
                            "نوع C ABI غير مدعوم في المعامل {} للدالة الخارجية '{}'",
                            i + 1,
                            func_name
                        ),
                        error_codes::SEM_TYPE_MISMATCH,
                        span,
                    );
                    return;
                }
            }
            if let Some(ref rt) = stmt.return_type {
                if !Self::is_c_abi_return_annotation(&rt.value) || !Self::is_c_abi_return_type(&ret_type)
                {
                    self.add_ownership_error(
                        format!(
                            "نوع C ABI غير مدعوم في نوع الإرجاع للدالة الخارجية '{}'",
                            func_name
                        ),
                        error_codes::SEM_TYPE_MISMATCH,
                        span,
                    );
                    return;
                }
            } else if !Self::is_c_abi_return_type(&ret_type) {
                self.add_ownership_error(
                    format!(
                        "نوع C ABI غير مدعوم في نوع الإرجاع للدالة الخارجية '{}'",
                        func_name
                    ),
                    error_codes::SEM_TYPE_MISMATCH,
                    span,
                );
                return;
            }
            // Register the C symbol for lowering.
            let c_sym_str = stmt.c_symbol.clone().unwrap();
            self.c_extern_symbols
                .insert(func_name.clone(), c_sym_str.clone());
            // Mirror into the SemanticArena so the Arena route and IR backend
            // see the same mapping.
            self.with_arena_mut(|arena| {
                let name_sym = arena.pool_mut().intern(&func_name);
                let c_sym = arena.pool_mut().intern(&c_sym_str);
                arena.register_c_extern_symbol(name_sym, c_sym);
            });
        }

        // F1: C-bound symbols are external C names, not runtime builtins; the
        // runtime ABI registry verifies ordinary externs only.
        if !is_c_bound {
            self.verify_extern_runtime_abi(
                &stmt.name.value,
                &param_types,
                &ret_type,
                self.span_of(&stmt.span),
            );
        }

        // Store the function return type for MIR-to-IR conversion
        self.add_function_return_type(func_name.clone(), ret_type.clone());

        // Register in the SemanticArena (and pending buffer) so the IR backend
        // can emit a `declare` for this extern (including C-bound symbols).
        self.add_function(func_name.clone(), param_types.clone(), ret_type.clone());

        let func_type = ShahinType::UnsafeFunction(param_types, Box::new(ret_type));
        let func_type_str = format!("{}", func_type); // Clone for printing

        // Track extern function name for special ownership handling
        self.extern_functions.insert(func_name.clone());

        // Use redefine so a Pass-0 pre-registered stub is upgraded without a
        // spurious AlreadyDefined error (stdlib externs may be forward-referenced).
        self.current_scope().redefine(func_name.clone(), func_type);

    }

    /// F1 (1.2): closed C ABI type set for C-bound externs.
    fn is_c_abi_param_type(ty: &ShahinType) -> bool {
        matches!(
            ty,
            ShahinType::Number
                | ShahinType::Int64
                | ShahinType::Int32
                | ShahinType::Float
                | ShahinType::Float64
                | ShahinType::Str
        ) || matches!(ty, ShahinType::Pointer(_))
    }

    fn is_c_abi_return_type(ty: &ShahinType) -> bool {
        Self::is_c_abi_param_type(ty) || matches!(ty, ShahinType::Void)
    }

    /// F1 (1.2): closed C ABI annotation spellings for a C-bound parameter.
    fn is_c_abi_param_annotation(annotation: &str) -> bool {
        matches!(
            annotation.trim(),
            "عدد"
                | "عدد64"
                | "i64"
                | "عدد32"
                | "i32"
                | "عشري"
                | "عشري64"
                | "f64"
                | "نص"
                | "مؤشر"
        )
    }

    /// F1 (1.2): closed C ABI annotation spellings for a C-bound return.
    fn is_c_abi_return_annotation(annotation: &str) -> bool {
        Self::is_c_abi_param_annotation(annotation)
            || matches!(annotation.trim(), "فراغ" | "فارغ" | "void")
    }

    /// The LLVM ABI type a declared extern type promises.
    ///
    /// `None` means the spelling carries no ABI commitment we can check
    /// (unresolved or aggregate types), so that position is not validated.
    fn extern_abi_type(&self, ty: &ShahinType) -> Option<crate::runtime_abi::LlvmType> {
        use crate::runtime_abi::LlvmType;
        Some(match ty {
            ShahinType::Void => LlvmType::Void,
            ShahinType::Boolean => LlvmType::I1,
            // Matches `mir_to_ir::shahin_type_to_ir`: Number/Int64/Char are i64,
            // every float spelling lowers to `double`.
            ShahinType::Number | ShahinType::Int64 | ShahinType::Char => LlvmType::I64,
            ShahinType::Int32 => LlvmType::I32,
            ShahinType::Float | ShahinType::Float64 | ShahinType::Float32 => LlvmType::Double,
            ShahinType::Str => LlvmType::Ptr,
            ShahinType::Pointer(_) | ShahinType::Ref(..) => LlvmType::Ptr,
            // Builtin collections are opaque `i8*` handles (see
            // `ShahinType::is_builtin_collection` in the IR backend).
            ShahinType::Array(..) => LlvmType::Ptr,
            // `بايت` is i8 in the backend and LlvmType has no i8 scalar.
            _ => return None,
        })
    }

    /// Reject an extern declaration that disagrees with the runtime ABI.
    ///
    /// The registry is the authority for the C boundary. Left unchecked, a
    /// declaration like `خارجي دالة ذاكرة_احصل(حجم: عدد) -> عدد` retypes the
    /// allocator's `i8*` return as an integer and silently turns raw pointer
    /// bits into a number (spec/04_ownership.md §3.6, INV-FFI-12).
    fn verify_extern_runtime_abi(
        &mut self,
        name: &str,
        params: &[ShahinType],
        ret: &ShahinType,
        span: Option<Span>,
    ) {
        use crate::runtime_abi::{RuntimeAbiSection, RuntimeAbiVerifier};

        let Some(registry) = self.runtime_abi_registry.as_ref() else {
            return;
        };
        let Some(func) = crate::ast_to_mir::builtin_runtime_name(name)
            .and_then(|c_name| registry.get(c_name))
            .or_else(|| registry.get(name))
            .or_else(|| registry.get_by_arabic(name))
        else {
            return;
        };

        // The legacy array entry points are a bit-slot protocol: `void*` slots
        // carry unboxed scalars, so `عدد` in the source declaration is correct
        // at the language level while the registry's `i8*` describes the slot.
        // They are outside the raw-pointer ownership boundary this check
        // enforces, and the whole array ABI is tracked separately as
        // E0.3.6 ABI-GOLDEN-DRIFT.
        if matches!(
            func.section,
            RuntimeAbiSection::Array | RuntimeAbiSection::Array2d
        ) {
            return;
        }

        let c_name = func.c_name.to_string();
        let declared_params: Vec<Option<crate::runtime_abi::LlvmType>> =
            params.iter().map(|ty| self.extern_abi_type(ty)).collect();
        let declared_return = self.extern_abi_type(ret);
        let mismatches = RuntimeAbiVerifier::new(registry).verify_extern_signature(
            &c_name,
            &declared_params,
            declared_return.as_ref(),
        );

        for mismatch in mismatches {
            use crate::runtime_abi::AbiSignatureMismatch;
            let detail = match &mismatch {
                AbiSignatureMismatch::ParamCount { declared, expected } => format!(
                    "عدد المعاملات المعلن {} لكن وقت التشغيل يتوقع {}",
                    declared, expected
                ),
                AbiSignatureMismatch::ParamType {
                    index,
                    declared,
                    expected,
                } => format!(
                    "المعامل {} معلن '{}' لكن وقت التشغيل يتوقع '{}'",
                    index + 1,
                    declared.as_str(),
                    expected.as_str()
                ),
                AbiSignatureMismatch::ReturnType { declared, expected } => format!(
                    "نوع الإرجاع المعلن '{}' لكن وقت التشغيل يتوقع '{}'",
                    declared.as_str(),
                    expected.as_str()
                ),
            };
            self.add_ownership_error(
                format!(
                    "توقيع الدالة الخارجية '{}' لا يطابق ABI وقت التشغيل '{}': {}",
                    name, c_name, detail
                ),
                error_codes::OWN_FFI_ABI_MISMATCH,
                span,
            );
        }
    }

    fn analyze_for_statement(&mut self, stmt: &ForStatement) {
        let var_name = stmt.variable.value.clone();

        // Analyze start and end expressions
        self.analyze_expression(stmt.start.as_ref());
        self.analyze_expression(stmt.end.as_ref());

        self.push_scope();
        let _ = self.current_scope().define(var_name, ShahinType::Number);

        self.in_loop = true;
        // AO-LOOP-MOVE-01: see `analyze_while_expression`.
        let body_entry = self.ownership.take_snapshot();
        self.analyze_block_statement(&stmt.body);
        self.check_loop_body_moves(&body_entry);
        self.in_loop = false;

        self.pop_scope();
    }

    fn analyze_c_for_statement(&mut self, stmt: &CForStatement) {
        // Analyze init statement (if any)
        if let Some(init) = &stmt.init {
            self.analyze_statement(init.as_ref());
        }

        // Analyze condition (if any)
        if let Some(cond) = &stmt.condition {
            self.analyze_expression(cond.as_ref());
        }

        // Analyze update (if any)
        if let Some(upd) = &stmt.update {
            self.analyze_expression(upd.as_ref());
        }

        self.push_scope();
        self.in_loop = true;
        // AO-LOOP-MOVE-01: see `analyze_while_expression`.
        let body_entry = self.ownership.take_snapshot();
        self.analyze_block_statement(&stmt.body);
        self.check_loop_body_moves(&body_entry);
        self.in_loop = false;
        self.pop_scope();
    }

    fn analyze_unsafe_block(&mut self, stmt: &UnsafeBlockStatement) {
        let previous_depth = self.unsafe_depth;
        self.unsafe_depth = previous_depth.saturating_add(1);
        self.analyze_block_statement(&stmt.body);
        self.unsafe_depth = previous_depth;
    }

    fn analyze_block_statement(&mut self, block: &BlockStatement) {
        // Enter new scope in ownership system
        self.ownership.enter_scope();

        // #172 (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01 / G5): a bare `ارجع`
        // that is not the block's last statement is not the arm/block's terminal
        // value-return, so it must not constrain the inferred return type (its
        // trailing statements are unreachable and outside result extraction).
        // Only bare returns are affected: an `اذا`/block statement establishes
        // terminality for its own inner statements when it is analysed below.
        let last_index = block.statements.len().saturating_sub(1);
        for (index, stmt) in block.statements.iter().enumerate() {
            let nonterminal_return = index < last_index
                && stmt
                    .as_ref()
                    .as_any()
                    .downcast_ref::<ReturnStatement>()
                    .is_some();
            let saved_suppress = self.suppress_return_type_check;
            if nonterminal_return {
                self.suppress_return_type_check = true;
            }
            self.analyze_statement(stmt.as_ref());
            self.suppress_return_type_check = saved_suppress;
        }

        // AO-LEGACY-REBORROW-FALSE-REJECT-01: re-judge the borrow-conflict pairs
        // this forward walk could not decide (a borrow that read dead at the
        // second borrow site but whose holder is used again later in this scope).
        // Resolve before the exit bookkeeping so the borrows are still active.
        let scope_id = *self.ownership.current_scope_id();
        for err in self.ownership.resolve_deferred_borrow_conflicts(scope_id) {
            self.add_ownership_error(
                format!("خطأ استعارة: {}", err),
                error_codes::OWN_CANNOT_BORROW,
                Self::ownership_error_span(&err),
            );
        }

        // Check for dangling references before exiting scope
        let dangling_refs = self.ownership.check_dangling_on_scope_exit();
        for (var_name, borrow_location) in dangling_refs {
            self.add_ownership_error(
                format!(
                    "مؤشر معلق: '{}' يخرج من النطاق لكنه لا يزال مُعار في السطر {}",
                    var_name, borrow_location.start.line
                ),
                error_codes::OWN_CANNOT_BORROW,
                Self::display_span(borrow_location),
            );
        }

        // Exit scope in ownership system
        self.ownership.exit_scope();
    }

    fn analyze_expression(&mut self, expr: &dyn Expression) -> ShahinType {
        // === Semantic Stack: cycle detection ===
        let desc = expr.token_literal();
        let desc_short: String = desc.chars().take(60).collect();
        let addr = expr as *const dyn Expression as *const () as usize;
        // Check if this exact address is already in the stack → cycle!
        if let Some(pos) = self.analysis_stack.iter().position(|(a, _)| *a == addr) {
            for (i, (a, d)) in self.analysis_stack.iter().rev().enumerate() {
                let marker = if *a == addr { " <-- RE-ENTRY" } else { "" };
            }
            for (i, (_a, d)) in self.analysis_stack.iter().enumerate() {
                let marker = if i >= pos { " <<< CYCLE PATH" } else { "" };
            }
            return ShahinType::Unknown;
        }
        // Recursion depth guard
        let _depth_scope = match self.recursion_guard.enter("analyze_expression") {
            Ok(scope) => scope,
            Err(e) => {
                let msg = format!(
                    "❌ عمق التكرار تجاوز الحد المسموح ({}). تحقق من وجود تكرار لا نهائي في '{}'",
                    e.limit, desc_short
                );
                self.diagnostics.push_message(msg);
                return ShahinType::Unknown;
            }
        };
        // Push, run inner logic, then always pop (covers ALL return paths)
        self.analysis_stack.push((addr, desc_short));
        let result = self.analyze_expression_inner(expr);
        self.analysis_stack.pop();
        result
    }

    fn analyze_expression_inner(&mut self, expr: &dyn Expression) -> ShahinType {
        let any = expr.as_any();

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let var_name = &ident.value;
            //eprintln!(
            //    "DEBUG analyze_expression Identifier: var_name='{}' ({:?})",
            //    var_name,
            //    var_name.as_bytes()
            //);

            // Special case: wildcard '_' is always allowed (e.g. in match patterns)
            if var_name == "_" {
                return ShahinType::Unknown; // Wildcard matches anything
            }

            // أولاً: تحقق إذا كان هناك type override
            if let Some(override_type) = self.var_type_overrides.get(var_name).cloned() {
                return override_type;
            }

            // Canonical path: check type override by LocalId
            let local_id = self.get_or_create_local_id(var_name);
            if let Some(override_type) = self.var_type_overrides_by_id.get(&local_id).cloned() {
                return override_type;
            }

            // ثانياً: تحقق إذا كان المتغير معرّفاً في النطاق
            if let Some(var_type) = self.current_scope().get(var_name) {
                // ثالثاً: إذا كان موجوداً، تحقق من حالة الملكية
                let local_id = self.get_or_create_local_id(var_name);
                let is_moved = self.ownership.is_moved(local_id);
                if var_name == "ح" || var_name == "تي" {
                }

                // NLL: Update last use location for this variable
                let node_span = self.span_of(&ident.span);
                let use_span = node_span.unwrap_or_else(|| Span::new(0, 0)); // ← موقع #152-11: update_last_use — حكم (ذيل nll_end_for). التحويل بربط مباشر من ident.span
                self.ownership
                    .update_last_use(local_id, crate::ownership::Location::from_span(&use_span));

                // AO-LEGACY-MUT-BORROW-LIVENESS-01 (#104): the read itself is
                // the use the live mutable borrow forbids. Checked after the
                // last-use update (the shared NLL rule reads the holder's), and
                // suppressed while analyzing a borrow target.
                let read_span = self.span_of(&ident.span);
                self.check_read_while_mutably_borrowed(local_id, read_span);

                if is_moved {
                    let _local_type = format!("{:?}", var_type);
                    // AO-SEMANTIC-FABRICATED-SPAN-01 §3.5: العارض يمرّر موضع العقدة
                    // الحقيقي إن وُجد مصدر إزاحة، ويظل غائباً بصدق بخلاف ذلك.
                    let node_span = self.span_of(&ident.span);
                    self.add_ownership_error(
                        format!(
                            "خطأ ملكية: استخدام متغير منقول (Moved Value) '{}'",
                            var_name
                        ),
                        error_codes::OWN_USE_AFTER_MOVE,
                        node_span,
                    );
                }

                // التحقق من التقاط closure: إذا كنا داخل جسم closure
                // والمتغير ليس من معاملات closure بل من نطاق خارجي
                if self.closure_capture_active.is_some() {
                    // المتغير موجود في السلسلة (بما في ذلك النطاقات الخارجية)
                    // تحقق إذا لم يكن في النطاق المباشر (معاملات closure)
                    if !self
                        .scopes
                        .last()
                        .map(|s| s.contains_immediate(var_name))
                        .unwrap_or(false)
                    {
                        // هذا متغير من نطاق خارجي → يجب التقاطه
                        if let Some(ref mut captures) = self.closure_capture_active {
                            if !captures.contains(var_name) {
                                captures.push(var_name.clone());
                            }
                        }
                        // تسجيل قراءة/نقل في المحلّل المتقدم
                        let local_id = self.get_or_create_local_id(var_name);
                        if let Some(ref mut analyzer) = self.closure_capture_analyzer {
                            if self.closure_is_move {
                                analyzer.record_move(local_id);
                            } else {
                                analyzer.record_read(local_id);
                            }
                        }
                    }
                }

                return var_type;
            } else {
                // Check if this identifier is a type name (for static method calls like TypeName.method())
                let normalized = Self::normalize_arabic_name(var_name);
                if let Some(fields) = self.get_struct(&normalized) {
                    return ShahinType::Struct(normalized, fields);
                }

                // Also check if it's an enum type name
                if let Some(variants) = self.get_enum(&normalized) {
                    return ShahinType::Enum(normalized, variants);
                }

                self.add_error(
                    format!("المتغير '{}' غير معرّف", var_name),
                    // D-3 (M3): the concrete `Identifier` is in scope (`ident`),
                    // so its own span is the honest site of the undefined
                    // reference — the same node the moved-use error below names.
                    self.span_of(&ident.span),
                    SemanticErrorType::UndefinedVariable,
                );
                return ShahinType::Unknown;
            }
        }

        if let Some(_int) = any.downcast_ref::<IntegerLiteral>() {
            return ShahinType::Number;
        }

        if let Some(_float) = any.downcast_ref::<FloatLiteral>() {
            return ShahinType::Float;
        }

        if let Some(_string) = any.downcast_ref::<StringLiteral>() {
            return ShahinType::Str;
        }

        if let Some(_bool) = any.downcast_ref::<BooleanLiteral>() {
            return ShahinType::Boolean;
        }

        if let Some(infix) = any.downcast_ref::<InfixExpression>() {
            return self.analyze_infix_expression(infix);
        }

        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            return self.analyze_prefix_expression(prefix);
        }

        if let Some(call) = any.downcast_ref::<CallExpression>() {
            return self.analyze_call_expression(call);
        }

        if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            return self.analyze_if_expression(if_expr);
        }

        if let Some(if_let_expr) = any.downcast_ref::<IfLetExpression>() {
            return self.analyze_if_let_expression(if_let_expr);
        }

        if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            return self.analyze_while_expression(while_expr);
        }

        if let Some(while_let_expr) = any.downcast_ref::<WhileLetExpression>() {
            return self.analyze_while_let_expression(while_let_expr);
        }

        if let Some(repeat_expr) = any.downcast_ref::<RepeatExpression>() {
            return self.analyze_repeat_expression(repeat_expr);
        }

        if let Some(array) = any.downcast_ref::<ArrayLiteral>() {
            return self.analyze_array_literal(array);
        }

        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            return self.analyze_index_expression(index);
        }

        if let Some(slice) = any.downcast_ref::<SliceExpression>() {
            return self.analyze_slice_expression(slice);
        }

        if let Some(field_access) = any.downcast_ref::<FieldAccess>() {
            return self.analyze_field_access(field_access);
        }

        if let Some(struct_literal) = any.downcast_ref::<StructLiteral>() {
            return self.analyze_struct_literal(struct_literal);
        }

        if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
            return self.analyze_match_expression(match_expr);
        }

        if let Some(enum_constructor) = any.downcast_ref::<EnumConstructor>() {
            return self.analyze_enum_constructor(enum_constructor);
        }

        if let Some(enum_access) = any.downcast_ref::<EnumVariantAccess>() {
            return self.analyze_enum_variant_access(enum_access);
        }

        if let Some(try_catch) = any.downcast_ref::<TryCatchExpression>() {
            return self.analyze_try_catch_expression(try_catch);
        }

        if let Some(throw) = any.downcast_ref::<ThrowExpression>() {
            return self.analyze_throw_expression(throw);
        }

        if let Some(question) = any.downcast_ref::<QuestionExpression>() {
            return self.analyze_question_expression(question);
        }

        if let Some(await_expr) = any.downcast_ref::<AwaitExpression>() {
            return self.analyze_await_expression(await_expr);
        }

        if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            return self.analyze_method_call(method_call);
        }

        if let Some(cast) = any.downcast_ref::<CastExpression>() {
            return self.analyze_cast_expression(cast);
        }

        if let Some(ref_expr) = any.downcast_ref::<ReferenceExpression>() {
            return self.analyze_reference_expression(ref_expr);
        }

        if let Some(deref_expr) = any.downcast_ref::<DereferenceExpression>() {
            return self.analyze_dereference_expression(deref_expr);
        }

        // Handle SomeExpression (optional with value)
        if let Some(some_expr) = any.downcast_ref::<crate::ast::SomeExpression>() {
            let inner_type = self.analyze_expression(some_expr.value.as_ref());
            return ShahinType::Optional(Box::new(inner_type));
        }

        // Handle NoneExpression (optional without value)
        if let Some(_none_expr) = any.downcast_ref::<crate::ast::NoneExpression>() {
            // For None, we return Optional<Unknown> - type will be inferred from context
            return ShahinType::Optional(Box::new(ShahinType::Unknown));
        }

        // Handle NullExpression (null pointer literal)
        if let Some(_null_expr) = any.downcast_ref::<crate::ast::NullExpression>() {
            return ShahinType::Pointer(Box::new(ShahinType::Void));
        }

        if let Some(func) = any.downcast_ref::<FunctionLiteral>() {
            return self.analyze_function_literal(func);
        }

        if let Some(cond) = any.downcast_ref::<crate::ast::ConditionalExpression>() {
            return self.analyze_conditional_expression(cond);
        }

        if let Some(block_expr) = any.downcast_ref::<BlockExpression>() {
            self.push_scope();
            self.analyze_block_statement(&block_expr.block);
            self.pop_scope();
            return ShahinType::Unknown;
        }

        if let Some(loop_expr) = any.downcast_ref::<crate::ast::LoopExpression>() {
            return self.analyze_loop_expression(loop_expr);
        }

        if let Some(closure) = any.downcast_ref::<ClosureLiteral>() {
            return self.analyze_closure_literal(closure);
        }

        ShahinType::Unknown
    }

    fn analyze_conditional_expression(
        &mut self,
        expr: &crate::ast::ConditionalExpression,
    ) -> ShahinType {
        // First handle the discriminant (if any, i.e., match/switch style)
        let disc_type = if let Some(disc) = &expr.discriminant {
            self.analyze_expression(disc.as_ref())
        } else {
            ShahinType::Boolean // default for if/iflet style
        };

        let mut seen_values: Vec<i64> = Vec::new();
        // AO-LEGACY-PATTERN-BINDING-LOST-01: pattern bindings are typed from the
        // resolved discriminant, the same value `analyze_match_expression` feeds
        // to `analyze_pattern` (a `طابق` on a type variable must bind the variable's
        // solution, not the variable).
        let resolved_disc = self.resolve_type(disc_type.clone());

        // Process each branch
        for branch in &expr.branches {
            // AO-LEGACY-PATTERN-BINDING-LOST-01: the `اذا دع` pattern and its
            // initialiser type are carried here (the initialiser is evaluated in
            // the enclosing scope, where its operands live) and the binding is
            // declared in the arm scope below.
            let mut iflet_binding: Option<(Pattern, ShahinType)> = None;
            match &branch.kind {
                crate::ast::ConditionalBranchKind::Condition(c) => {
                    let c_type = self.analyze_expression(c.as_ref());
                    if !self.unify(c_type.clone(), ShahinType::Boolean, None) {
                        self.add_error(
                            format!("شرط يجب أن يكون من نوع منطقي، وليس من نوع '{}'", c_type),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }
                crate::ast::ConditionalBranchKind::IfLet(pat, init) => {
                    // AO-LEGACY-PATTERN-BINDING-LOST-01: evaluate the initialiser
                    // in the enclosing scope (its operands live there) and carry
                    // the pattern + narrowed type into the arm scope below, where
                    // the binding is declared. `IfLetExpression` already does
                    // exactly this (`analyze_if_let_expression`); the normalized
                    // arm did not, so `اذا دع س = خ { ص: عدد = س }` failed E20001.
                    let init_type = self.analyze_expression(init.as_ref());
                    iflet_binding = Some((pat.clone(), init_type));
                }
                // AO-LEGACY-PATTERN-BINDING-LOST-01: the arm's bindings are
                // declared in the per-branch scope below, not here, because a
                // binding must not outlive the arm it belongs to.
                crate::ast::ConditionalBranchKind::Pattern(_) => {}
                crate::ast::ConditionalBranchKind::SwitchValue(v) => {
                    let arm_type = self.analyze_expression(v.as_ref());
                    if !self.unify(arm_type.clone(), disc_type.clone(), None) {
                        self.add_error(
                            format!(
                                "نوع قيمة الحالة '{}' لا يتطابق مع نوع المحدد '{}'",
                                arm_type, disc_type
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                    if let Some(int_lit) = v.as_ref().as_any().downcast_ref::<IntegerLiteral>() {
                        if seen_values.contains(&int_lit.value) {
                            self.add_error(
                                format!("قيمة مكررة '{}' في جملة اختر/طابق", int_lit.value),
                                self.span_of(&expr.span),
                                SemanticErrorType::DuplicateCase,
                            );
                        }
                        seen_values.push(int_lit.value);
                    }
                }
                crate::ast::ConditionalBranchKind::Default => {}
            }

            // Now analyze the consequence
            let branch_snap = self.ownership.take_snapshot();
            self.push_scope();
            // AO-LEGACY-PATTERN-BINDING-LOST-01 — declare the arm's pattern
            // bindings INSIDE this arm's scope, then analyse the body.
            //
            // `normalize_program` rewrites every `طابق` into this node
            // (normalizer.rs `match_to_conditional`), and the semantic walk
            // receives the NORMALIZED program while MIR lowering receives the
            // ORIGINAL one (`main.rs`: `analyze_with_arena(&normalized_program)`).
            // `analyze_match_expression` — the only visitor that called
            // `analyze_pattern` — therefore never ran on the default CLI, and
            // this arm was a silent no-op. Measured: `طابق ش { شكل::دائره(ن) => ن }`,
            // `بعض(ص) => ص` and `نجاح(ق) => ق` all failed `[errorE20001]` on
            // the payload name, which is why SRP-01 kept Option/Result payloads
            // in separate probes. The pattern was never a constraint here, so
            // an unknown-variable use inside an arm was accepted only because
            // nothing declared the binding — never because it was checked.
            if let crate::ast::ConditionalBranchKind::Pattern(pattern) = &branch.kind {
                self.analyze_pattern(pattern, &resolved_disc, self.span_of(&expr.span));
            }
            // AO-LEGACY-PATTERN-BINDING-LOST-01: `اذا دع س = خ` binds `س` to the
            // narrowed payload of `خ`, in this arm's scope only — the same rule
            // `analyze_if_let_expression` applies to the unnormalized node and the
            // arena applies under IFLET-01. A non-option/result initialiser is
            // rejected rather than bound to the whole value, so `اذا دع س = 5`
            // cannot become a silent accept.
            if let Some((pat, init_type)) = &iflet_binding {
                let resolved_init = self.resolve_type(init_type.clone());
                match narrowed_iflet_type(&resolved_init) {
                    Ok(inner) => {
                        let bind_type = inner.unwrap_or(ShahinType::Unknown);
                        match pat {
                            Pattern::Binding(name) => {
                                let _ = self.current_scope().define(name.clone(), bind_type);
                            }
                            other => {
                                // `اذا دع بعض(ص) = خ` and friends: the payload names
                                // come from the pattern, typed by the narrowed value.
                                self.analyze_pattern(
                                    other,
                                    &ShahinType::Optional(Box::new(bind_type)),
                                    self.span_of(&expr.span),
                                );
                            }
                        }
                    }
                    Err(()) => {
                        self.add_error(
                            format!(
                                "تعبير 'اذا دع' يتطلب نوع خيار (Optional) أو نتيجه (Result) وليس '{}'",
                                resolved_init
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }
            }
            self.analyze_expression(branch.consequence.as_ref());
            let dangling = self.ownership.check_dangling_on_scope_exit();
            for (var_name, borrow_location) in dangling {
                self.add_ownership_error(
                    format!("مؤشر معلق: '{}' يخرج من النطاق في ذراع شرطي", var_name),
                    error_codes::OWN_CANNOT_BORROW,
                    Some(borrow_location),
                );
            }
            self.pop_scope();
            // Branches of a conditional are mutually exclusive paths: only one
            // executes. Restore ownership state so moves inside this branch do
            // not leak into the next branch (parallels analyze_if_expression).
            self.ownership.restore_snapshot(&branch_snap);
        }

        // Process default if available
        if let Some(default) = &expr.default {
            let default_snap = self.ownership.take_snapshot();
            self.push_scope();
            self.analyze_expression(default.as_ref());
            let dangling = self.ownership.check_dangling_on_scope_exit();
            for (var_name, borrow_location) in dangling {
                self.add_ownership_error(
                    format!("مؤشر معلق: '{}' يخرج من النطاق في افتراضي", var_name),
                    error_codes::OWN_CANNOT_BORROW,
                    Some(borrow_location),
                );
            }
            self.pop_scope();
            self.ownership.restore_snapshot(&default_snap);
        }

        ShahinType::Unknown // For now, we'll handle type unification later
    }

    /// AO-LOOP-BODY-BLIND-SPOT-01 — the normalized AST's loop node.
    ///
    /// `normalize_program` rewrites `WhileExpression`/`RepeatExpression` into this
    /// node (normalizer.rs `while_to_loop`/`repeat_to_loop`), and the semantic walk
    /// receives the NORMALIZED program (`main.rs`:
    /// `analyzer.analyze_with_arena(&normalized_program, ..)`) while the MIR lowering
    /// receives the ORIGINAL one. This visitor used to analyse nothing and return
    /// `Unknown`, so every statement inside a loop body was invisible to type
    /// checking, scope checking and the ownership engine on the default CLI path —
    /// measured: `س = "نص" + 5` and `متغير ص = س` (move) inside `طالما (1==1) { .. }`
    /// both compiled clean without `--arena`.
    ///
    /// The return type stays `Unknown` on purpose: `طالما`/`بينما`/`كرر` are used as
    /// statements here, and changing the lattice value this node contributes would
    /// alter type inference for unrelated programs. What was missing was the walk.
    fn analyze_loop_expression(&mut self, expr: &crate::ast::LoopExpression) -> ShahinType {
        match &expr.kind {
            crate::ast::LoopKind::While(cond) => {
                let cond_type = self.analyze_expression(cond.as_ref());
                if cond_type != ShahinType::Boolean && cond_type != ShahinType::Unknown {
                    self.add_error(
                        format!("شرط الحلقة يجب أن يكون منطقي، لكنه {}", cond_type),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
            crate::ast::LoopKind::Repeat(count) => {
                self.analyze_expression(count.as_ref());
            }
        }

        // Same entry check `analyze_while_expression` runs on the parser AST.
        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): موضع عقدة الحلقة الحقيقية.
        let node_span = self.span_of(&expr.span);
        let loop_span = node_span.unwrap_or_else(|| Span::new(0, 0));
        let loop_errors = self
            .ownership
            .validate_loop_borrow(&crate::ownership::Location::from_span(&loop_span));
        for err in loop_errors {
            let span = Self::ownership_error_span(&err);
            self.add_ownership_error(err.to_string(), error_codes::OWN_CANNOT_BORROW, span);
        }

        self.in_loop = true;
        self.push_scope();
        // AO-LOOP-MOVE-01: see `analyze_while_expression`.
        let body_entry = self.ownership.take_snapshot();
        self.analyze_block_statement(&expr.body);
        self.check_loop_body_moves(&body_entry);
        self.pop_scope();
        self.in_loop = false;

        ShahinType::Unknown
    }

    /// P0-b: classify an assignment target as a provable store place.
    ///
    /// `None` means the target is a supported place shape. `Some(reason)` means
    /// the compiler cannot address the store and would silently write it into a
    /// dead temporary, so the program is rejected instead.
    ///
    /// Indexed targets are accepted when every step is a storage location the
    /// lowerer can address through the runtime: the array base must be stable
    /// (variable / field path / nested element), and any field written through
    /// an element must be a field of that element's struct. `local[i] = v`
    /// lowers to `shahin_array_set`; `local[i].field = v` and `local[i][j] = v`
    /// lower to the element-lvalue runtime handles.
    fn unsupported_assignment_target(&mut self, target: &dyn Expression) -> Option<String> {
        if Self::store_target_has_index(target) {
            return self.indexed_store_target_issue(target);
        }
        let any = target.as_any();
        if any.downcast_ref::<Identifier>().is_some() {
            return None;
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return self.non_index_place_issue(deref.expression.as_ref());
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.non_index_place_issue(prefix.right.as_ref());
            }
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return self.non_index_place_issue(field.object.as_ref());
        }
        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            return self.indexed_store_target_issue(index);
        }
        Some(
            "إسناد غير مدعوم: الطرف الأيسر ليس موقع تخزين قابلًا للتحقق (متغير، أو حقل، أو تفريغ مؤشر)"
                .to_string(),
        )
    }

    /// True when an index appears anywhere on the store path.
    fn store_target_has_index(target: &dyn Expression) -> bool {
        let any = target.as_any();
        if any.downcast_ref::<IndexExpression>().is_some() {
            return true;
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return Self::store_target_has_index(field.object.as_ref());
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            return prefix.operator == "*" && Self::store_target_has_index(prefix.right.as_ref());
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return Self::store_target_has_index(deref.expression.as_ref());
        }
        false
    }

    /// Decompose a store path into its outermost index and the field names above
    /// it (`م[0].س.ص` → root `م[0]`, fields `[س, ص]`).
    fn store_chain_root<'a>(
        target: &'a dyn Expression,
        fields: &mut Vec<String>,
    ) -> Option<&'a IndexExpression> {
        let any = target.as_any();
        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            return Some(index);
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            let root = Self::store_chain_root(field.object.as_ref(), fields)?;
            fields.push(field.field.value.clone());
            return Some(root);
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return Self::store_chain_root(prefix.right.as_ref(), fields);
            }
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return Self::store_chain_root(deref.expression.as_ref(), fields);
        }
        None
    }

    /// Best-effort static type of an expression WITHOUT running analysis. Used
    /// only for shape decisions, so an unresolvable expression yields `None`
    /// and the later analysis reports the real error.
    fn expr_static_type(&mut self, expr: &dyn Expression) -> Option<ShahinType> {
        let any = expr.as_any();
        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let ty = self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(&ident.value))?;
            return Some(self.resolve_type(ty));
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            let mut object = self.expr_static_type(field.object.as_ref())?;
            loop {
                match object {
                    ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => object = *inner,
                    other => {
                        object = other;
                        break;
                    }
                }
            }
            let ShahinType::Struct(_, fields) = object else {
                return None;
            };
            let name = &field.field.value;
            return fields
                .iter()
                .find(|(n, _)| n == name || n == &name.replace('\u{0647}', "\u{0629}"))
                .map(|(_, ty)| ty.clone());
        }
        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            let mut base = self.expr_static_type(index.left.as_ref())?;
            loop {
                match base {
                    ShahinType::Array(inner, _) => return Some(*inner),
                    ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => base = *inner,
                    _ => return None,
                }
            }
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.deref_static_type(prefix.right.as_ref());
            }
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return self.deref_static_type(deref.expression.as_ref());
        }
        None
    }

    fn deref_static_type(&mut self, expr: &dyn Expression) -> Option<ShahinType> {
        match self.expr_static_type(expr)? {
            ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => Some(*inner),
            _ => None,
        }
    }

    /// A field/deref path is a store place only while every step is a storage
    /// location: no index may appear anywhere in the path, and the root must be
    /// a variable, another field, or a dereference.
    fn non_index_place_issue(&mut self, base: &dyn Expression) -> Option<String> {
        let any = base.as_any();
        if any.downcast_ref::<Identifier>().is_some() {
            return None;
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return self.non_index_place_issue(field.object.as_ref());
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return self.non_index_place_issue(deref.expression.as_ref());
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return self.non_index_place_issue(prefix.right.as_ref());
            }
        }
        Some(
            "إسناد غير مدعوم: أساس المسار ليس موقع تخزين (متغيرًا أو حقلًا أو تفريغ مؤشر)".to_string(),
        )
    }

    /// The base of an index must be a stable storage location. A call result or
    /// literal produces a temporary container, so writing into it is lost when
    /// the temporary dies; those shapes stay rejected.
    fn unstable_index_base_issue(base: &dyn Expression) -> Option<String> {
        let any = base.as_any();
        if any.downcast_ref::<Identifier>().is_some() {
            return None;
        }
        if let Some(field) = any.downcast_ref::<FieldAccess>() {
            return Self::unstable_index_base_issue(field.object.as_ref());
        }
        if let Some(index) = any.downcast_ref::<IndexExpression>() {
            return Self::unstable_index_base_issue(index.left.as_ref());
        }
        if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            if prefix.operator == "*" {
                return Self::unstable_index_base_issue(prefix.right.as_ref());
            }
        }
        if let Some(deref) = any.downcast_ref::<DereferenceExpression>() {
            return Self::unstable_index_base_issue(deref.expression.as_ref());
        }
        Some(
            "إسناد غير مدعوم: أساس الفهرسة يجب أن يكون موقع تخزين مستقرًا (متغيرًا أو حقلًا أو تفريغ مؤشر)، وليس تعبيرًا مؤقتًا"
                .to_string(),
        )
    }

    /// Validate an indexed store path (P0-b). Every indexed step must be an
    /// array, and the final element must be addressable: a whole element, or a
    /// field path on an aggregate element.
    fn indexed_store_target_issue(&mut self, target: &dyn Expression) -> Option<String> {
        let mut fields = Vec::new();
        let Some(root) = Self::store_chain_root(target, &mut fields) else {
            return Some(
                "إسناد غير مدعوم: مسار الإسناد لا ينتهي إلى عنصر مصفوفة يمكن تخفيضه".to_string(),
            );
        };

        let mut cursor = root;
        loop {
            if let Some(issue) = Self::unstable_index_base_issue(cursor.left.as_ref()) {
                return Some(issue);
            }
            if let Some(base_ty) = self.expr_static_type(cursor.left.as_ref()) {
                let is_array = match &base_ty {
                    ShahinType::Array(_, _) => true,
                    ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                        matches!(**inner, ShahinType::Array(_, _))
                    }
                    _ => false,
                };
                if !is_array {
                    return Some(format!(
                        "إسناد غير مدعوم: أساس الفهرسة من نوع '{}' وليس مصفوفة، ولا يمكن الإسناد إلى عنصر فيه",
                        base_ty
                    ));
                }
            }
            let next = cursor.left.as_any().downcast_ref::<IndexExpression>();
            match next {
                Some(inner) => cursor = inner,
                None => break,
            }
        }

        if fields.is_empty() {
            return None;
        }
        // A field written through an element addresses the aggregate the slot
        // holds. A primitive element has no fields; reject with the shape
        // reason instead of letting the store target a non-struct.
        let element_ty = match self.expr_static_type(root) {
            Some(ty) => ty,
            None => return None,
        };
        let mut element = element_ty;
        loop {
            match element {
                ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => element = *inner,
                other => {
                    element = other;
                    break;
                }
            }
        }
        if !matches!(element, ShahinType::Struct(_, _)) {
            return Some(
                "إسناد غير مدعوم: عنصر المصفوفة ليس هيكلًا، ولا يمكن الإسناد إلى حقل فيه".to_string(),
            );
        }
        None
    }

    /// AO-LEGACY-MUT-BORROW-LIVENESS-01 (#104): refuse a READ of a place while
    /// a LIVE mutable borrow of that place exists.
    ///
    /// The arena walk already asks `OwnershipSystem::check_access(Read)` at the
    /// full place of every identifier / field / index read
    /// (`ownership_pass.rs:572-580`, `1537`, `1751`, `1767`). The legacy
    /// semantic path only consulted borrow state for a bare-identifier STORE
    /// (`:7121-7140`) and for the right-hand side of an assignment
    /// (`:7278-7287`), so a field read `ج.قيمة` and a by-value argument
    /// `خذ(ج)` were accepted while `ر = &متحرك ج` was still live — the two
    /// filed witnesses of #104.
    ///
    /// Liveness is the shared NLL rule (`is_borrow_live_at`): with a bound
    /// holder the borrow ends at the holder's last use, so a read AFTER that
    /// use stays legal (the P6/T16 reborrow case). This function is pure
    /// validation; it changes no borrow state.
    fn check_read_while_mutably_borrowed(&mut self, local_id: LocalId, span: Option<Span>) {
        if self.suppress_borrow_read_check {
            return;
        }
        // AO-LEGACY-READ-CHECK-NULL-SPAN-01 (measured 2026-11-09): the NLL
        // liveness predicate orders uses by source position. Without an
        // injected `SourceManager` every span is the dummy `(0,0)`, so the
        // borrow's start, its holder's last use and this read all compare
        // equal and `is_borrow_live_at` reports EVERY holdered borrow live —
        // a legal `&متحرك` + later read was refused in every null-resolver
        // harness (`tests/golden/ownership/mut_borrow_move`,
        // `tests/ownership_field_store.rs` x3). The same programs are accepted
        // by the CLI, which does inject positions (measured). With no
        // positional evidence the premise "the borrow is still live at this
        // read" cannot be established, so the front-end must not invent it —
        // the same reason move-while-borrowed is left to the canonical MIR/NLL
        // channel below. The check stays armed whenever a real position
        // exists (the #104 witnesses are CLI-measured and unaffected).
        let Some(span) = span else {
            return;
        };
        let location = crate::ownership::Location::from_span(&span);
        if let Err(e) = self.ownership.check_access(
            &crate::ownership::Place::Variable(local_id),
            crate::ownership::AccessKind::Read,
            location,
        ) {
            // E30002 is the code the legacy route already uses for every
            // borrow conflict (`خطأ استعارة: ...`), so the new refusal joins
            // the existing family instead of inventing a code.
            let span = Self::ownership_error_span(&e);
            self.add_ownership_error(e.to_string(), error_codes::OWN_CANNOT_BORROW, span);
        }
    }

    fn analyze_infix_expression(&mut self, expr: &InfixExpression) -> ShahinType {
        let operator = &expr.operator;

        let right_type: ShahinType;
        let mut lhs_store_type: Option<ShahinType> = None;

        // Assignment - need to mark as moved BEFORE analyzing right side
        //println!("    📝 معالجة infix: operator='{}'", operator);
        //eprintln!("DEBUG analyze_infix_expression: operator='{}' line={}", operator, self.current_line);
        if operator == "=" {
            // First analyze the right side to get its type
            right_type = self.analyze_expression(expr.right.as_ref());
            let resolved_right = self.resolve_type(right_type.clone());

            // A void call produces no value; binding it would silently yield 0.
            if matches!(resolved_right, ShahinType::Void) {
                // D-3 / #147 step 3: the assignment node carries a real byte
                // span; resolve it instead of relying on the old fabricated root.
                let node_span = self.span_of(&expr.span);
                self.add_error(
                    "لا يمكن إسناد نتيجة تعبير لا يُرجع قيمة (فارغ)".to_string(),
                    node_span,
                    SemanticErrorType::TypeMismatch,
                );
            }

            // P0-a fail-closed invariant: a store must target a place whose
            // storage identity the compiler can prove. Indexed targets and
            // field paths crossing an index are currently lowered into a
            // temporary read of the target, so the assignment is silently
            // lost. Reject them here, before the left side is analyzed as a
            // read, so the real reason is reported (not a misleading moved-
            // value error) and nothing reaches lowering.
            if let Some(reason) = self.unsupported_assignment_target(expr.left.as_ref()) {
                // D-3 / #147 step 3: E30012 and friends now report at the
                // assignment node's real (line, column) when the source text
                // was injected — the contract's regression criterion.
                let node_span = self.span_of(&expr.span);
                self.add_ownership_error(
                    reason,
                    error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET,
                    node_span,
                );
                return ShahinType::Unknown;
            }

            // A store's left operand is a place. Only a bare identifier is
            // handled by the scope/borrow logic below; every other place must be
            // analyzed like a read, otherwise `*p = v` and `p.field = v` skipped
            // the pointer/unsafe checks that reads enforce (a raw-pointer store
            // was accepted in safe code and lowered to an unguarded `store`).
            if expr.left.as_any().downcast_ref::<Identifier>().is_none() {
                let lt = self.analyze_expression(expr.left.as_ref());
                if expr.left.as_any().downcast_ref::<FieldAccess>().is_some() {
                    lhs_store_type = Some(self.resolve_type(lt));
                } else if let Some(prefix) = expr.left.as_any().downcast_ref::<PrefixExpression>() {
                    if prefix.operator == "*" {
                        lhs_store_type = Some(self.resolve_type(lt));
                    }
                }
            }

            // === OWNERSHIP CHECK: Mutation while borrowed ===
            if let Some(left_ident) = expr.left.as_any().downcast_ref::<Identifier>() {
                let var_name = &left_ident.value;
                let local_id = self.get_or_create_local_id(var_name);
                if self.ownership.is_borrowed(local_id) {
                    // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): استعارة نشطة — عرض فقط (رقم سطر الرسالة من سجل الاستعارة). التحويل بربط مباشر من left_ident.span
                    let node_span = self.span_of(&left_ident.span);
                    let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                    let borrow_loc = self
                        .ownership
                        .get_borrow_location(local_id)
                        .unwrap_or_else(|| span.clone());
                    self.add_error(
                        format!(
                            "لا يمكن تعديل المتغير '{}' بينما توجد استعارة نشطة (استعارة في السطر {})",
                            var_name, borrow_loc.start.line
                        ),
                        node_span,
                        SemanticErrorType::OwnershipError,
                    );
                }

                // تسجيل كتابة متغير ملتقط داخل closure
                let write_local_id = self.get_or_create_local_id(var_name);
                if let Some(ref mut analyzer) = self.closure_capture_analyzer {
                    if let Some(ref mut captures) = self.closure_capture_active {
                        // تحقق إذا كان المتغير ليس من معاملات closure بل من نطاق خارجي
                        if !self
                            .scopes
                            .last()
                            .map(|s| s.contains_immediate(var_name))
                            .unwrap_or(false)
                        {
                            // المتغير مكتوب داخل closure ← MutBorrow
                            analyzer.record_write(write_local_id);
                            // تأكد من إضافته إلى قائمة الملتقطات إذا لم يكن موجوداً
                            if !captures.contains(var_name) {
                                captures.push(var_name.clone());
                            }
                        }
                    }
                }

                // A plain reassignment keeps the binding's DECLARED type and
                // checks the RHS against it (arena: check_type_compatible).
                // The old code replaced the type with the RHS, so `س = <pointer>`
                // was accepted for `متغير س: نص`. Only an unresolved binding
                // (bare `متغير س`) adopts the RHS type.
                if self.current_scope().contains(var_name) {
                    let declared = self
                        .current_scope()
                        .get(var_name)
                        .map(|ty| self.resolve_type(ty));
                    let unresolved = declared
                        .as_ref()
                        .map(|ty| {
                            matches!(ty, ShahinType::Unknown | ShahinType::TypeVar(_) | ShahinType::Void)
                        })
                        .unwrap_or(true);
                    // Unresolved binding (bare `متغير س`): adopt RHS type.
                    // Resolved binding: keep declared type and check RHS.
                    let effective = if unresolved {
                        right_type.clone()
                    } else {
                        let declared_ty = declared.unwrap();
                        let resolved_right = self.resolve_type(right_type.clone());
                        self.unify(declared_ty.clone(), resolved_right, self.span_of(&expr.span));
                        declared_ty
                    };
                    self.var_type_overrides
                        .insert(var_name.clone(), effective.clone());
                    let local_id = self.get_or_create_local_id(var_name);
                    self.var_type_overrides_by_id
                        .insert(local_id, effective.clone());
                    for scope in self.scopes.iter_mut().rev() {
                        if let Some(var) = scope.variables.get_mut(var_name) {
                            var.var_type = effective.clone();
                            break;
                        }
                    }
                }
            }

            // === DANGLING REFERENCE CHECK ===
            if matches!(resolved_right, ShahinType::Ref(_, _)) {
                if let Some(left_ident) = expr.left.as_any().downcast_ref::<Identifier>() {
                    let left_var = &left_ident.value;
                    if let Some(right_ref) =
                        expr.right.as_any().downcast_ref::<ReferenceExpression>()
                    {
                        if let Some(inner_ident) =
                            right_ref.expression.as_any().downcast_ref::<Identifier>()
                        {
                            let borrowed_var = &inner_ident.value;
                            let left_local = self.get_or_create_local_id(left_var);
                            let right_local = self.get_or_create_local_id(borrowed_var);

                            let would_dangle = self
                                .ownership
                                .would_create_dangling_ref(left_local, right_local);

                            if would_dangle {
                                self.add_ownership_error(
                                    format!(
                                        "مؤشر معلق: '{}' يخرج من النطاق الحالي لكن '{}' (المُعار في النطاق الخارجي) لا يزال يشير إليه",
                                        borrowed_var, left_var
                                    ),
                                    error_codes::OWN_CANNOT_BORROW,
                                    self.span_of(&expr.span),
                                );
                            }

                            self.ref_targets
                                .insert(left_var.clone(), borrowed_var.clone());
                            // I11.0.5 Phase 4.4A.2: Also register in canonical map by LocalId
                            self.ref_targets_by_id.insert(left_local, right_local);
                        }
                    }
                }
            }

            // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): Move unless Copy.
            // The host is checked too, against the canonical carrier
            // (`materialize_move_facts_ast`: an `=` fact is recorded only when the
            // destination is a bound identifier or a struct field). An element
            // store `أ[1] = ب` and a store through a pointer lower to the runtime
            // setter, which duplicates caller memory into the slot, so the source
            // stays live; calling that a transfer was a false `E30003`.
            let lhs_is_transfer_host = expr.left.as_any().downcast_ref::<Identifier>().is_some()
                || expr.left.as_any().downcast_ref::<FieldAccess>().is_some();
            // The source half of the transfer question is the shared predicate
            // (WP-L1b), so this door and the canonical carrier cannot drift.
            let source_is_value_read =
                crate::transfer_source::classify_value_read_source(expr.right.as_ref(), None, None)
                    .is_some();
            if !self.is_copy_for_move(&resolved_right) {
                if let Some(right_ident) = expr.right.as_any().downcast_ref::<Identifier>() {
                    // ADR-OWNERSHIP-ARGUMENT-TRANSFER-01: assigning from a
                    // by-value parameter duplicates caller memory; the
                    // parameter is not consumed and stays readable. The RHS was
                    // already analyzed as a read above, so a real use-after-move
                    // of it is still reported there.
                    if lhs_is_transfer_host
                        && !source_is_value_read
                        && !self.is_byval_param(&right_ident.value)
                    {
                        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): نقل إسناد — حكم (Err⟷يوسم moved؛ MWB مكتوم). التحويل بربط مباشر من right_ident.span
                        let node_span = self.span_of(&right_ident.span);
                        let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                        let local_id = self.get_or_create_local_id(&right_ident.value);

                        // Move the variable. Move-while-borrowed is left to the
                        // canonical MIR/NLL channel (E40001) for the same reason
                        // as the declaration door: the front-end liveness
                        // oracle cannot prove a borrow ended.
                        let moved_id = self.get_or_create_local_id("__assigned__");
                        if let Err(e) = self.ownership.move_variable(
                            local_id,
                            moved_id,
                            crate::ownership::Location::from_span(&span),
                        ) {
                            if !matches!(
                                e,
                                crate::ownership::OwnershipError::MoveWhileBorrowed { .. }
                            ) {
                                self.add_ownership_error(
                                    e.to_string(),
                                    error_codes::OWN_CANNOT_MOVE,
                                    Self::ownership_error_span(&e),
                                );
                            }
                        }
                    }
                } else if let Some(field_access) = expr.right.as_any().downcast_ref::<FieldAccess>() {
                    // AO-LEGACY-PARTIAL-MOVE-01: `ب = ص.حقل` moves the field
                    // out of `ص`; record a partial move.
                    if let Some(obj_ident) = field_access.object.as_any().downcast_ref::<Identifier>() {
                        let struct_local = self.get_or_create_local_id(&obj_ident.value);
                        let node_span = self.span_of(&expr.span);
                        let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                        self.ownership.register_partial_move(
                            struct_local,
                            &field_access.field.value,
                            span,
                        );
                    }
                }
            } else {
                // For Copy types: check that we're not reading while mutably borrowed
                // (Shared borrow allows reading, but mutable borrow does not)
                if let Some(right_ident) = expr.right.as_any().downcast_ref::<Identifier>() {
                    let local_id = self.get_or_create_local_id(&right_ident.value);
                    // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): Copy read check — عرض فقط. التحويل بربط مباشر من right_ident.span
                    let node_span = self.span_of(&right_ident.span);
                    let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                    if let Err(e) = self.ownership.can_use_variable(local_id, span) {
                        let span = Self::ownership_error_span(&e);
                        self.add_ownership_error(e.to_string(), error_codes::OWN_CANNOT_MOVE, span);
                    }
                }
            }

            // AO-LEGACY-PARTIAL-MOVE-01: reassigning a field (`ص.ح = ق`) restores
            // that field, so clear it from the partial-move state (mirroring arena).
            if let Some(field_access) = expr.left.as_any().downcast_ref::<FieldAccess>() {
                if let Some(obj_ident) = field_access.object.as_any().downcast_ref::<Identifier>() {
                    let struct_local = self.get_or_create_local_id(&obj_ident.value);
                    self.ownership.clear_partial_move_field(struct_local, &field_access.field.value);
                }
            }

            // Type-check the store against the LHS place's type (field or
            // deref target), mirroring the arena route. A bare store of a
            // pointer into a `نص`/`عدد`/byte slot must be rejected on both.
            if let Some(declared_ty) = &lhs_store_type {
                let unresolved = matches!(
                    declared_ty,
                    ShahinType::Unknown | ShahinType::TypeVar(_) | ShahinType::Void
                );
                if !unresolved {
                    let resolved_right = self.resolve_type(right_type.clone());
                    self.unify(
                        declared_ty.clone(),
                        resolved_right,
                        self.span_of(&expr.span),
                    );
                }
            }

            return right_type;
        } else {
            // For other operators, analyze both sides normally
            let left_type = self.analyze_expression(expr.left.as_ref());
            right_type = self.analyze_expression(expr.right.as_ref());

            // Logical operators
            if operator == "و" || operator == "أو" {
                // NOTE: Don't error on comparison results since they may be inferred later.
                // Just check if they're compatible.
                if false && (left_type != ShahinType::Boolean || right_type != ShahinType::Boolean)
                {
                    self.add_error(
                        format!("العملية المنطقية '{}' تتطلب قيمتين منطقيتين", operator),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
                return ShahinType::Boolean;
            }

            // Comparison operators
            if operator == "=="
                || operator == "!="
                || operator == "<"
                || operator == ">"
                || operator == "<="
                || operator == ">="
            {
                let _ = self.unify(left_type.clone(), right_type.clone(), None);
                return ShahinType::Boolean;
            }

            // Arithmetic and Bitwise operators
            if ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"].contains(&operator.as_str()) {
                // Unify operands for type inference
                let unified = self.unify(left_type.clone(), right_type.clone(), None);

                let l = self.resolve_type(left_type);
                let r = self.resolve_type(right_type);

                // RC2 (spec/03_operators.md §3.1): نص + نص → نص (ربط نصوص)
                if operator == "+" && l == ShahinType::Str && r == ShahinType::Str {
                    return ShahinType::Str;
                }

                // RC2: '+' يرفض أي تركيبة غير (عدد+عدد) أو (نص+نص) — لا تحويلات ضمنية.
                // الأنواع غير المعروفة (معاملات بلا تعليمة نوع) تُستثنى — الاستدلال يُكملها.
                if operator == "+"
                    && !(is_numeric_for_add(&l) && is_numeric_for_add(&r))
                    && !matches!(l, ShahinType::Unknown | ShahinType::TypeVar(_))
                    && !matches!(r, ShahinType::Unknown | ShahinType::TypeVar(_))
                {
                    if unified {
                        self.add_error(
                            format!("العملية '+' تتطلب عدد+عدد أو نص+نص وليس {} مع {}", l, r),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }

                // AO-LEGACY-STR-MUL-ACCEPT-01 (#174): parity with the arena rule
                // (semantic_arena.rs visit_infix_expression). '-', '*', '/' and '%'
                // require numeric operands; before this, legacy typed `نص * نص` as
                // Number and MIR lowering emitted `ptrtoint` + `mul` on two string
                // pointers (an accepted program with a meaningless integer result).
                // Unknown/TypeVar operands stay lenient, exactly as in the arena.
                if matches!(operator.as_str(), "-" | "*" | "/" | "%") {
                    for operand in [&l, &r] {
                        if !is_numeric_for_add(operand)
                            && !matches!(operand, ShahinType::Unknown | ShahinType::TypeVar(_))
                        {
                            self.add_error(
                                format!("العملية '{}' تتطلب أرقاماً وليس {}", operator, operand),
                                self.span_of(&expr.span),
                                SemanticErrorType::TypeMismatch,
                            );
                        }
                    }
                }

                // Float result if either operand is float
                if l == ShahinType::Float || r == ShahinType::Float {
                    return ShahinType::Float;
                }

                return ShahinType::Number;
            }

            ShahinType::Unknown
        }
    }

    fn analyze_prefix_expression(&mut self, expr: &PrefixExpression) -> ShahinType {
        let right_type = self.analyze_expression(expr.right.as_ref());

        if expr.operator == "ليس" || expr.operator == "!" {
            if right_type != ShahinType::Boolean {
                self.add_error(
                    format!("عامل 'ليس' يتطلب قيمة منطقية، لكنه получил {}", right_type),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
            return ShahinType::Boolean;
        }

        if expr.operator == "-" || expr.operator == "~" {
            if right_type == ShahinType::Float {
                return ShahinType::Float;
            }
            return ShahinType::Number;
        }

        if expr.operator == "*" {
            self.require_unsafe_for_raw_pointer(&right_type, self.span_of(&expr.span));
            return match right_type {
                ShahinType::Ref(ref inner, _) => *inner.clone(),
                ShahinType::Pointer(ref inner) => *inner.clone(),
                _ => right_type,
            };
        }

        right_type
    }

    /// Rust-style reference coercion at an argument position: a `&mut T`
    /// argument satisfies a `&T` parameter. Kept out of `unify` (which stays
    /// exact) so assignments, returns and generic inference cannot silently
    /// accept a mutability mismatch.
    fn coerce_mut_ref_argument(&mut self, expected: &ShahinType, actual: &ShahinType) -> bool {
        match (expected, actual) {
            (ShahinType::Ref(exp_inner, false), ShahinType::Ref(act_inner, true)) => {
                self.unify((**exp_inner).clone(), (**act_inner).clone(), None)
            }
            _ => false,
        }
    }

    fn analyze_call_expression(&mut self, expr: &CallExpression) -> ShahinType {
        let func_name = expr.function.string();
        if crate::builtin_registry::builtin_requires_unsafe(&func_name) && self.unsafe_depth == 0 {
            self.add_error(
                format!(
                    "Calling raw pointer builtin '{}' requires an explicit unsafe block (غير_آمن)",
                    func_name
                ),
                self.span_of(&expr.span),
                SemanticErrorType::InvalidOperation,
            );
        }
        if self.extern_functions.contains(&func_name) && self.unsafe_depth == 0 {
            self.add_error(
                format!(
                    "Calling external function '{}' requires an explicit unsafe block",
                    func_name
                ),
                self.span_of(&expr.span),
                SemanticErrorType::InvalidOperation,
            );
        }

        // Analyze arguments once and store their types
        let mut arg_types = Vec::new();
        // AO-LEGACY-MUT-BORROW-LIVENESS-01 (#104): an explicit `&…` / `&متحرك …`
        // argument creates a borrow that lasts only for the call. It used to stay
        // in `active_borrows` forever (no holder was ever bound to it), so once
        // reads started consulting borrow state the first later read of the
        // variable was a false reject. The ids are collected here and ended with
        // the auto-borrows below, at the same call-duration end point.
        let mut explicit_arg_borrows: Vec<usize> = Vec::new();
        for arg in &expr.arguments {
            let was_reference = arg.as_any().downcast_ref::<ReferenceExpression>().is_some();
            let arg_type = self.analyze_expression(arg.as_ref());
            if was_reference {
                if let Some(borrow_id) = self.last_reference_borrow.take() {
                    explicit_arg_borrows.push(borrow_id);
                }
            }
            arg_types.push(arg_type);
        }

        // A void call produces no value; an argument position can never hold it.
        for (index, arg_type) in arg_types.iter().enumerate() {
            if matches!(self.resolve_type(arg_type.clone()), ShahinType::Void) {
                self.add_error(
                    format!(
                        "المعامل {} للدالة '{}' تعبير لا يُرجع قيمة (فارغ)",
                        index + 1,
                        func_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        // Extern function values retain their unsafe calling convention through
        // local bindings. Unknown function parameters infer a safe callable
        // signature here; passing an extern callable into one then fails type
        // unification instead of losing its safety requirement.
        if !self.extern_functions.contains(&func_name) {
            if let Some(raw_callee_type) = self.current_scope().get(&func_name) {
                let callee_type = self.resolve_type(raw_callee_type.clone());
                match callee_type {
                    ShahinType::UnsafeFunction(_, _) if self.unsafe_depth == 0 => {
                        self.add_error(
                            format!(
                                "Calling external function value '{}' requires an explicit unsafe block",
                                func_name
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::InvalidOperation,
                        );
                    }
                    ShahinType::Pointer(_) if self.unsafe_depth == 0 => {
                        self.add_error(
                            format!(
                                "Calling through raw function pointer '{}' requires an explicit unsafe block",
                                func_name
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::InvalidOperation,
                        );
                    }
                    ShahinType::TypeVar(_) => {
                        let inferred_callable =
                            ShahinType::Function(arg_types.clone(), Box::new(self.new_type_var()));
                        if !self.unify(raw_callee_type, inferred_callable, None) {
                            self.add_error(
                                format!(
                                    "Cannot prove that called value '{}' has a safe function type",
                                    func_name
                                ),
                                self.span_of(&expr.span),
                                SemanticErrorType::InvalidOperation,
                            );
                        }
                    }
                    ShahinType::Unknown => {
                        self.add_error(
                            format!(
                                "Cannot prove that called value '{}' has a safe function type",
                                func_name
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::InvalidOperation,
                        );
                    }
                    _ => {}
                }
            }
        }

        let normalized_func_name =
            crate::trait_checker::normalize_arabic_name(&func_name).to_lowercase();

        if let Some(expected_arity) = crate::builtin_registry::builtin_arity(&func_name) {
            if arg_types.len() != expected_arity {
                self.add_error(
                    format!(
                        "الدالة '{}' تتطلب {} معاملات، لكن تم تمرير {}",
                        func_name,
                        expected_arity,
                        arg_types.len()
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }

        // P3/F2: OS thread builtins are validated fail-closed on the Legacy
        // route too: `خيط_شغّل` takes a direct zero-capture one-parameter
        // numeric closure literal plus a numeric argument; `خيط_انتظر` takes
        // one numeric handle token.
        let folded_thread_name = crate::builtin_registry::lexer_fold_name(&func_name);
        if folded_thread_name == "خيط_شغّل" && expr.arguments.len() == 2 {
            let mut thread_ok = false;
            if let Some(closure) = expr.arguments[0].as_any().downcast_ref::<ClosureLiteral>() {
                let params_ok = closure.parameters.len() == 1
                    && match &closure.parameters[0].param_type {
                        None => true,
                        Some(ty) => ty.value == "عدد",
                    };
                let captures_ok = closure.captures.borrow().is_empty();
                let arg_ok = arg_types
                    .get(1)
                    .map(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number))
                    .unwrap_or(false);
                thread_ok = params_ok && captures_ok && arg_ok;
            }
            if !thread_ok {
                self.add_error(
                    "الدالة 'خيط_شغّل' تتطلب دالة مغلقة مباشرة بمعامل واحد من النوع عدد وبلا متغيرات ملتقطة، ومعاملاً عددياً".to_string(),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        } else if folded_thread_name == "خيط_انتظر" && expr.arguments.len() == 1 {
            let handle_ok = arg_types
                .first()
                .map(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number))
                .unwrap_or(false);
            if !handle_ok {
                self.add_error(
                    "الدالة 'خيط_انتظر' تتطلب مقبض خيط من النوع عدد".to_string(),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        // P3/F3: ownership-guarded cell builtins accept numeric tokens and
        // values only; non-numeric arguments are rejected fail-closed.
        let folded_cell_name = crate::builtin_registry::lexer_fold_name(&func_name);
        if matches!(
            folded_cell_name.as_str(),
            "خليه_ملكيه_جديده"
                | "خليه_ملكيه_اقفل"
                | "خليه_ملكيه_اقفل_محاوله"
                | "خليه_ملكيه_اقرا"
                | "خليه_ملكيه_اكتب"
                | "خليه_ملكيه_اضف"
                | "خليه_ملكيه_افتح"
                | "خليه_ملكيه_حرر"
                | "خليه_ملكيه_صالحه"
        ) {
            let all_numeric = arg_types
                .iter()
                .all(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number));
            if !all_numeric {
                self.add_error(
                    format!("الدالة '{}' تتطلب معاملات من النوع عدد", func_name),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        if matches!(
            normalized_func_name.as_str(),
            "مصفوفة_أزل"
                | "مصفوفة_ازل"
                | "مصفوفه_ازل"
                | "مصفوفة_أدرج"
                | "مصفوفة_ادرج"
                | "مصفوفه_ادرج"
        ) {
            let expected_args = if matches!(
                normalized_func_name.as_str(),
                "مصفوفة_أزل" | "مصفوفة_ازل" | "مصفوفه_ازل"
            ) {
                2
            } else {
                3
            };
            let numeric_array = match arg_types.first().map(|ty| self.resolve_type(ty.clone())) {
                Some(ShahinType::Array(element, _)) => {
                    matches!(element.as_ref(), ShahinType::Number)
                }
                _ => false,
            };
            let numeric_arguments = arg_types
                .iter()
                .skip(1)
                .all(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number));
            if arg_types.len() != expected_args || !numeric_array || !numeric_arguments {
                self.add_error(
                    format!(
                        "الدالة '{}' تتطلب مصفوفة<عدد> أحادية البعد، وفهرساً وقيمة من النوع عدد؛ النوع أو عدد المعاملات الممرر غير صالح",
                        func_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }

        if crate::builtin_registry::is_numeric_move_append(&func_name) {
            let direct_arguments = expr.arguments.len() == 2
                && expr
                    .arguments
                    .iter()
                    .all(|arg| arg.as_any().is::<Identifier>());
            let numeric_array = matches!(
                arg_types.first().map(|ty| self.resolve_type(ty.clone())),
                Some(ShahinType::Array(element, _)) if matches!(element.as_ref(), ShahinType::Number)
            );
            let numeric_source = arg_types
                .get(1)
                .map(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number))
                .unwrap_or(false);
            if !direct_arguments || !numeric_array || !numeric_source {
                self.add_error(
                    format!(
                        "الدالة '{}' تتطلب معرفين محليين مباشرين: مصفوفة<عدد> ثم قيمة عدد",
                        func_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }

        // SH-ARRAY-ALGORITHM-LOWERING-IMPL-01: sort/search are numeric-only.
        // Keep Legacy's type boundary aligned with Arena before MIR lowering.
        if crate::builtin_registry::is_numeric_only_array_algorithm(&func_name) {
            let numeric_array = matches!(
                arg_types.first().map(|ty| self.resolve_type(ty.clone())),
                Some(ShahinType::Array(element, _))
                    if matches!(element.as_ref(), ShahinType::Number)
            );
            let numeric_value = arg_types
                .get(1)
                .map(|ty| matches!(self.resolve_type(ty.clone()), ShahinType::Number))
                .unwrap_or(false);
            if arg_types.len() != 2 || !numeric_array || !numeric_value {
                self.add_error(
                    format!(
                        "الدالة '{}' تتطلب مصفوفة<عدد> أحادية البعد وقيمة من النوع عدد؛ النوع أو عدد المعاملات الممرر غير صالح",
                        func_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }
        // A normalized generic display call on a struct requires an explicit
        // printable-trait implementation; do not silently route aggregates to
        // the primitive print_i64 runtime entry point.
        if matches!(
            normalized_func_name.as_str(),
            "اطبع" | "اطبع_عدد" | "print_i64"
        ) && arg_types.len() == 1
        {
            if let ShahinType::Struct(struct_name, _) = self.resolve_type(arg_types[0].clone()) {
                let normalized_struct = Self::normalize_arabic_name(&struct_name);
                if !self.has_trait_impl("قابل_للطباعة", &normalized_struct) {
                    self.add_error(
                        format!(
                            "النوع '{}' لا يطبق السمة 'قابل_للطباعة' المطلوبة لاستدعاء اطبع",
                            struct_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::InvalidOperation,
                    );
                }
            }
        }

        if matches!(normalized_func_name.as_str(), "مصفوفة_احصل" | "مصفوفة_عين")
        {
            let collection_type = arg_types.first().map(|ty| self.resolve_type(ty.clone()));
            let element_needs_drop = collection_type.as_ref().map_or(true, |ty| {
                let element_type = match ty {
                    ShahinType::Array(inner, _) => Some(inner.as_ref()),
                    ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                        match inner.as_ref() {
                            ShahinType::Array(element, _) => Some(element.as_ref()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                element_type.map_or(true, ShahinType::needs_drop_for_collection_access)
            });
            let raw_access_is_unsafe = if normalized_func_name == "مصفوفة_احصل" {
                element_needs_drop
            } else {
                element_needs_drop
                    || arg_types
                        .get(2)
                        .map_or(true, ShahinType::needs_drop_for_collection_access)
            };

            // Debt-002 (SH-DIAG-ARENA-ARRAYS-SHA-01 §3.3): the guard is
            // fail-closed — it fires both when the element type is PROVEN
            // resource-owning AND when it is merely UNRESOLVED (Unknown /
            // TypeVar / non-array collection). Those are different evidence
            // states, and the diagnostic must not claim a violation that was
            // never established. The ACCEPT/REJECT verdict is unchanged in
            // both cases (InvalidOperation, hard error); only the message is
            // split so it states the actual reason.
            if raw_access_is_unsafe {
                // Recover the resolved collection type (and, when it is an
                // array, its element type) to classify the evidence state.
                let element_type: Option<&ShahinType> =
                    collection_type.as_ref().and_then(|ty| match ty {
                        ShahinType::Array(inner, _) => Some(inner.as_ref()),
                        ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                            match inner.as_ref() {
                                ShahinType::Array(element, _) => Some(element.as_ref()),
                                _ => None,
                            }
                        }
                        _ => None,
                    });
                // "Element type unknown" = the collection's element could not
                // be resolved to a concrete type. This covers: a collection
                // whose type is itself Unknown/TypeVar, a non-array collection
                // (no element to inspect), and an array whose element is
                // Unknown/TypeVar. A PROVEN resource-owning element is any
                // resolved type for which needs_drop_for_collection_access is
                // true WITHOUT falling into the Unknown arm — i.e. Str, Array,
                // Pointer, a struct/enum/optional whose fields need drop, a
                // builtin generic collection, or a generic param that needs
                // drop.
                let element_unresolved = match element_type {
                    None => true,
                    Some(ShahinType::Unknown) | Some(ShahinType::TypeVar(_)) => true,
                    Some(_) => false,
                };
                let message = if element_unresolved {
                    format!(
                        "لا يمكن استخدام '{}': نوع عنصر المجموعة غير معروف، لذا لا يمكن إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي",
                        func_name
                    )
                } else {
                    format!(
                        "لا يمكن استخدام '{}' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف",
                        func_name
                    )
                };
                self.add_error(
                    message,
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidOperation,
                );
            }
        }

        // Check for static method call: Type.method(args)
        // This is when expr.function is a FieldAccess with a type name as object
        use crate::ast::FieldAccess;
        if let Some(field_access) = expr.function.as_any().downcast_ref::<FieldAccess>() {
            if let Some(type_ident) = field_access
                .object
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
            {
                let type_name = type_ident.value.clone();
                let method_name = field_access.field.value.clone();

                // Normalize the type name for lookup (Arabic normalization)
                let normalized_type_name = type_name.replace('\u{0647}', "");

                // Check if this is a struct type (check both original and normalized names)
                let struct_lookup = self
                    .current_scope()
                    .get(&type_name)
                    .or_else(|| self.current_scope().get(&normalized_type_name));

                if let Some(ShahinType::Struct(struct_name, _)) = struct_lookup {
                    let struct_name_owned = struct_name.clone();

                    // Look up the static method in struct_methods
                    let method_result = self.get_struct_method(&struct_name_owned, &method_name);

                    if let Some((param_types, ret_type)) = method_result {

                        // Validate arguments
                        for (i, _arg_type) in arg_types.iter().enumerate() {
                            if i >= param_types.len() {
                                self.add_error(
                                    format!(
                                        "الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}",
                                        method_name,
                                        param_types.len(),
                                        arg_types.len()
                                    ),
                                    self.span_of(&expr.span),
                                    SemanticErrorType::InvalidArgument,
                                );
                                break;
                            }
                        }

                        return ret_type.clone();
                    } else {
                        // Method not found in struct methods
                        self.add_error(
                            format!(
                                "الطريقة '{}' غير موجودة في الهيكل '{}' ولا في سماته",
                                method_name, struct_name_owned
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::UndefinedVariable,
                        );
                        return ShahinType::Unknown;
                    }
                }
            }
        }

        // Check for enum constructor call: EnumType::Variant(args)
        use crate::ast::InfixExpression;
        if let Some(infix) = expr.function.as_any().downcast_ref::<InfixExpression>() {
            if infix.operator == "::" {
                if let Some(type_ident) =
                    infix.left.as_any().downcast_ref::<crate::ast::Identifier>()
                {
                    if let Some(variant_ident) = infix
                        .right
                        .as_any()
                        .downcast_ref::<crate::ast::Identifier>()
                    {
                        let enum_name = type_ident.value.clone();
                        let variant_name = variant_ident.value.clone();
                        let normalized_enum = Self::normalize_arabic_name(&enum_name);

                        if let Some(variants) = self.get_enum(&normalized_enum) {
                            if let Some(variant) = variants.iter().find(|v| v.name == variant_name)
                            {
                                if variant.fields.len() != expr.arguments.len() {
                                    self.add_error(
                                        format!(
                                            "متغير التعداد '{}::{}' يتوقع {} معاملات، لكن تم تمرير {}",
                                            enum_name, variant_name, variant.fields.len(), expr.arguments.len()
                                        ),
                                        self.span_of(&expr.span),
                                        SemanticErrorType::InvalidArgument,
                                    );
                                } else {
                                    for (i, arg) in expr.arguments.iter().enumerate() {
                                        let arg_type = self.analyze_expression(arg.as_ref());
                                        let expected_type = &variant.fields[i].1;
                                        if !self.unify(
                                            expected_type.clone(),
                                            arg_type.clone(),
                                            None,
                                        ) {
                                            self.add_error(
                                                format!(
                                                    "المعامل {} لمنشئ '{}::{}' غير متطابق: يتوقع {} وجد {}",
                                                    i + 1, enum_name, variant_name, expected_type, arg_type
                                                ),
                                                self.span_of(&expr.span),
                                                SemanticErrorType::TypeMismatch,
                                            );
                                        }
                                    }
                                }
                                return ShahinType::Enum(enum_name, variants.clone());
                            }
                        }
                    }
                }
            }
        }

        // AO-LEGACY-RESULT-CTOR-SIG-01 (#68): `نجاح(ق)` / `فشل(خ)` are the
        // builtin Result constructors, not calls to a registered function. The
        // arena path types them before its callee walk (`semantic_arena.rs`,
        // `visit_call_expression`: `Result(payload, Unknown)` /
        // `Result(Unknown, payload)`); this path fell through to the
        // ownership-signature lookup and reported E30010 for EVERY call, so the
        // three G8 Result gates (`tests/g8_iflet_gates.rs`: g8_2, g8_8, g8_9)
        // were red for a registration reason, not a narrowing one. Mirroring the
        // arena rule here (same slot order, same one-argument contract, same
        // shadowing of a same-named user function) keeps one constructor
        // definition across both routes. The base is spelled `نتيجة` because
        // that is the hamza form `string_to_type` produces for an annotation
        // (`نتيجه<…>` normalizes to it), so a declared `نتيجه<عدد، نص>` unifies
        // with the constructed value by name; the unknown slot unifies with any
        // concrete annotation on the other side.
        if func_name == "نجاح" || func_name == "فشل" {
            if expr.arguments.len() != 1 {
                self.add_error(
                    format!(
                        "إنشاء '{}' يتطلب وسيطاً واحداً وجد {}",
                        func_name,
                        expr.arguments.len()
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidArgument,
                );
            }
            let payload = arg_types.first().cloned().unwrap_or(ShahinType::Unknown);
            let slots = if func_name == "نجاح" {
                vec![payload, ShahinType::Unknown]
            } else {
                vec![ShahinType::Unknown, payload]
            };
            // Same call-duration cleanup as the ordinary call path below (#104):
            // an explicit `&…` argument ends with the constructor call.
            let end_line = self.current_line;
            for borrow_id in explicit_arg_borrows {
                self.ownership
                    .end_borrow(borrow_id, crate::ownership::Location::new(end_line, 1));
            }
            return ShahinType::Generic("نتيجة".to_string(), slots);
        }

        // Ownership: use FunctionOwnershipSignature exclusively
        // (Phase B.3: no fallback paths — signature-only)
        //
        // `AO-E30003-DIAGNOSTIC-CONTRACT-01` (guards 2 and 3). Two different defects used
        // to share one message and one code here:
        //
        //   * the callee EXISTS (the analyzer knows it) but its ownership signature was
        //     never registered -> a compiler-internal registration gap. It is a
        //     whole-program property, so it is reported ONCE by
        //     `validate_ownership_signatures` under `OWN_MISSING_SIGNATURE` (E30010);
        //     reporting it here as well produced one copy per call site. It must NEVER
        //     be reported as "unknown function" -- that would be a false claim about the
        //     user's program.
        //   * the callee does NOT exist anywhere -> a name-resolution diagnostic
        //     (E20014). The witness is the same set the coverage pass uses, so the two
        //     decisions cannot disagree: `discovered_functions` (populated by the
        //     discovery pass before any call is analyzed) plus `function_return_types`.
        let func_sig = self
            .ownership
            .function_signatures()
            .get(&func_name)
            .cloned();
        let func_sig_params: Vec<Option<ParamOwnership>> = match &func_sig {
            Some(sig) => expr
                .arguments
                .iter()
                .enumerate()
                .map(|(i, _)| sig.params.get(i).cloned())
                .collect(),
            None => {
                // `AO-E30003-DIAGNOSTIC-CONTRACT-01`, measured outcome: the per-call site
                // CANNOT decide "the callee does not exist". The name reaching this point
                // may belong to a function that exists but is invisible here -- a caller
                // whose declaration was broken by a parse error, a prelude module analyzed
                // in a phase where the discovery pass has not run, an extern that
                // pre-registration could not turn into a signature. Reporting "unknown
                // function" for any of those is a false claim about the user's program, and
                // the measured counterexample (`src/stdlib/خيوط.sha`, a declared extern)
                // does exactly that.
                //
                // What IS true at this point, unconditionally, is that the ownership
                // signature table has no entry for this name. That is what is reported --
                // under its own code (`OWN_MISSING_SIGNATURE`, E30010) so that `E30003`
                // goes back to meaning "use after move". The claim "unknown function" is
                // NOT made here; distinguishing it needs a witness this phase does not own.
                //
                // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01` splits one case out of that, because
                // it is provably a different fact: the name IS declared, by the standard
                // library prelude, and this build implements no backend for it (91 of the
                // 128 prelude declarations). E30010 would call that a compiler registration
                // bug and E20014 would call the name unknown; the user did nothing wrong
                // either way and the compiler is not broken either. It gets its own code
                // (E20024) and says what is missing: the implementation.
                if self.is_unsupported_stdlib_name(&func_name) {
                    self.add_error(
                        crate::stdlib_authority::unsupported_message(&func_name),
                        self.span_of(&expr.span),
                        SemanticErrorType::UnsupportedStdlibOperation,
                    );
                    Vec::new()
                } else {
                    self.add_error(
                        format!(
                            "توقيع الملكية مفقود للدالة '{}': لا يوجد توقيع مسجَّل بهذا الاسم",
                            func_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::OwnershipSignatureMissing,
                    );
                    Vec::new()
                }
            }
        };
        let mut borrowed_locals: Vec<(LocalId, String)> = Vec::new();
        for (i, arg) in expr.arguments.iter().enumerate() {
            if let Some(ident) = arg.as_any().downcast_ref::<Identifier>() {
                let sig_ownership = func_sig_params.get(i).cloned().flatten();

                if let Some(param_ownership) = sig_ownership {
                    match param_ownership {
                        ParamOwnership::Borrow | ParamOwnership::MutBorrow => {
                            let borrow_kind = if param_ownership == ParamOwnership::MutBorrow {
                                BorrowKind::Mutable
                            } else {
                                BorrowKind::Shared
                            };
                            // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): استعارة وسيط — حكم (بداية سجل borrow). التحويل بربط مباشر من ident.span
                            let node_span = self.span_of(&ident.span);
                            let span = node_span.unwrap_or_else(|| Span::new(0, 0));
                            let local_id = self.get_or_create_local_id(&ident.value);
                            let _ =
                                self.ownership
                                    .borrow(local_id, &ident.value, borrow_kind, span);
                            borrowed_locals.push((local_id, ident.value.clone()));
                        }
                        // A by-value argument is a READ of caller memory, not a
                        // transfer (continuation 20's ratified parameter contract).
                        // The canonical move carrier (`materialize_move_facts_ast`)
                        // has no Call host, so the MIR operand stays `Copy`, the
                        // callee never drops the parameter, and every owning
                        // destination fed from it receives its own duplicate. A
                        // caller-side move record here had no counterpart in the
                        // lowered MIR: it rejected a legal later use (E30003) of a
                        // value that was never consumed. A callee that actually
                        // releases its parameter is still judged by the release
                        // axis (U1/R1), so nothing here weakens the verdict.
                        ParamOwnership::Move | ParamOwnership::Copy => {
                            // AO-LEGACY-PARTIAL-MOVE-01: passing a partially-moved
                            // struct by value is refused.
                            let local_id = self.get_or_create_local_id(&ident.value);
                            if self.ownership.is_partially_moved(local_id) {
                                self.add_ownership_error(
                                    format!("لا يمكن استخدام '{}' بعد نقل حقل منه", ident.value),
                                    error_codes::OWN_CANNOT_MOVE,
                                    self.span_of(&ident.span),
                                );
                            }
                        }
                    }
                }
            }
        }

        // End borrows after the call — the borrow was only needed for the call
        // duration. Explicit `&…` / `&متحرك …` arguments (#104) end here too, by
        // borrow id, so a later read of the borrowed variable is legal again.
        let end_line = self.current_line;
        for (local_id, _) in &borrowed_locals {
            self.ownership
                .end_borrows_at_last_use(*local_id, crate::ownership::Location::new(end_line, 1));
        }
        for borrow_id in explicit_arg_borrows {
            self.ownership
                .end_borrow(borrow_id, crate::ownership::Location::new(end_line, 1));
        }

        // Check if function is defined (check function registry first for pre-registered helper functions)
        let func_lookup = self
            .get_function(&func_name)
            .map(|(params, ret)| ShahinType::Function(params.clone(), Box::new(ret.clone())))
            .or_else(|| self.current_scope().get(&func_name));
        if let Some(func_type) = func_lookup {
            // Resolve an inferred callable local after its use established the
            // signature. Do not resolve registered function signatures here:
            // they must stay fresh per call so ordinary polymorphic inference
            // does not become accidentally monomorphic after the first use.
            let func_type = match func_type {
                ShahinType::TypeVar(id) => self.resolve_type(ShahinType::TypeVar(id)),
                other => other,
            };
            // Check if it's a generic function
            let (fresh_func_type, param_mapping) =
                if let Some(gp_infos) = self.get_generic_function(&func_name).map(|s| s.to_vec()) {
                    let mut mapping = HashMap::new();
                    let mut fresh_vars = Vec::new();

                    for info in gp_infos {
                        {
                            let id = info.type_var;
                            let fresh_v = self.new_type_var();
                            mapping.insert(id, fresh_v.clone());
                            fresh_vars.push((fresh_v, info.bounds));
                        }
                    }

                    let fresh_ty = self.freshen_type_internal(func_type, &mut mapping);
                    (fresh_ty, fresh_vars)
                } else {
                    let ft = self.freshen_type(func_type);
                    (ft, Vec::new())
                };
            if let ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) =
                fresh_func_type
            {
                // Array-new adopting element type (P1/T5): adopt the parameter's
                // element type for `مصفوفة_ج herself` arguments.
                for i in 0..params.len().min(arg_types.len()) {
                    if let ShahinType::Array(_, _) = &params[i] {
                        if Self::contains_array_new_call(expr.arguments[i].as_ref()) {
                            arg_types[i] = params[i].clone();
                        }
                    }
                }
                let is_generic_call = !param_mapping.is_empty();
                let mut generic_call_valid = true;

                // Explicit turbofish arguments are authoritative. Bind them to
                // the fresh variables before checking value arguments, so a
                // mismatch cannot be inferred away from the actual value.
                if !expr.generic_args.is_empty() {
                    if !is_generic_call || expr.generic_args.len() != param_mapping.len() {
                        generic_call_valid = false;
                        self.generic_soundness_failed = true;
                        self.add_error(
                            format!(
                                "الدالة '{}' لا يطابق عدد المعاملات النوعية الصريحة: تتطلب {} لكن تم تقديم {}",
                                func_name,
                                param_mapping.len(),
                                expr.generic_args.len()
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::InvalidArgument,
                        );
                    } else {
                        for ((fresh_var, _), type_name) in
                            param_mapping.iter().zip(expr.generic_args.iter())
                        {
                            let explicit_type = self.string_to_type(type_name);
                            if matches!(explicit_type, ShahinType::Unknown | ShahinType::Void)
                                || !self.unify(fresh_var.clone(), explicit_type, None)
                            {
                                generic_call_valid = false;
                                self.generic_soundness_failed = true;
                                self.add_error(
                                    format!(
                                        "استدعاء الدالة '{}' لا يطابق النوع الصريح المعلن للمعامل '{}'",
                                        func_name, type_name
                                    ),
                                    self.span_of(&expr.span),
                                    SemanticErrorType::TypeMismatch,
                                );
                            }
                        }
                    }
                }

                if arg_types.len() != params.len() {
                    if is_generic_call {
                        generic_call_valid = false;
                        self.generic_soundness_failed = true;
                    }
                    self.add_error(
                        format!(
                            "الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}",
                            func_name,
                            params.len(),
                            arg_types.len()
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::InvalidArgument,
                    );
                }

                for (i, arg_type) in arg_types.iter().enumerate() {
                    if is_generic_call && !expr.generic_args.is_empty() && !generic_call_valid {
                        break;
                    }
                    if i >= params.len() {
                        break;
                    }
                    let param_type = params[i].clone();

                    let is_explicit_generic = is_generic_call && !expr.generic_args.is_empty();
                    let resolved_param = self.resolve_type(param_type.clone());
                    let resolved_arg = self.resolve_type(arg_type.clone());
                    let explicit_mismatch = is_explicit_generic && resolved_param != resolved_arg;

                    if explicit_mismatch {
                        // Do not call unify on a known contradiction: unify's
                        // general diagnostic would duplicate the more precise
                        // explicit-generic error below.
                        generic_call_valid = false;
                        self.generic_soundness_failed = true;
                        self.add_error(
                            format!(
                                "المعامل {} للدالة '{}' لا يطابق النوع الصريح المعلن: المتوقع '{}' والممرر '{}'",
                                i + 1,
                                func_name,
                                resolved_param,
                                resolved_arg
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    } else if !self.unify(param_type.clone(), arg_type.clone(), None)
                        && !self.coerce_mut_ref_argument(&param_type, &arg_type)
                    {
                        // P1/T1: a generic call whose argument does not fit the
                        // substituted parameter has no sound substitution. It
                        // must not publish a required instantiation or claim
                        // generic soundness (previously the two-argument
                        // conflict `foo(42, "نص")` still queued T=عدد).
                        if is_generic_call {
                            generic_call_valid = false;
                            self.generic_soundness_failed = true;
                        }
                        let resolved_param = self.resolve_type(params[i].clone());
                        let resolved_arg = self.resolve_type(arg_type.clone());
                        self.add_error(
                            format!(
                                "المعامل {} للدالة '{}' يتوقع نوع '{}'، لكن تم تمرير '{}'",
                                i + 1,
                                func_name,
                                resolved_param,
                                resolved_arg
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }

                // After unification, check trait bounds for generic parameters.
                let mut concrete_types = Vec::new();
                for (fresh_v, bounds) in param_mapping {
                    let resolved_v = self.resolve_type(fresh_v);
                    let innermost = resolved_v.extract_innermost().clone();
                    if !self.check_trait_bounds(&innermost, &bounds, None) {
                        generic_call_valid = false;
                        self.generic_soundness_failed = true;
                    }
                    if matches!(innermost, ShahinType::Unknown) {
                        generic_call_valid = false;
                        self.generic_soundness_failed = true;
                    }
                    concrete_types.push(innermost);
                }

                // Never publish an invalid explicit/inferred generic request.
                if generic_call_valid && !concrete_types.is_empty() {
                    self.required_instantiations
                        .entry(func_name.clone())
                        .or_insert_with(HashSet::new)
                        .insert(concrete_types);
                }

                let result_ty = self.resolve_type(*ret);
                return result_ty;
            }
        }

        // The array mutators/accessors take the array VALUE. A reference
        // (`&مصفوفة`) is a pointer to the descriptor, not the descriptor: the
        // runtime would read an array header out of the reference cell and
        // abort ("invalid array"). Reject the call fail-closed here.
        if matches!(
            func_name.as_str(),
            "مصفوفة_اضف"
                | "مصفوفه_اضف"
                | "مصفوفة_أضف"
                | "مصفوفة_عين"
                | "مصفوفه_عين"
                | "مصفوفة_احصل"
                | "مصفوفه_احصل"
                | "مصفوفة_طول"
                | "مصفوفه_طول"
        ) {
            if let Some(first) = arg_types.first() {
                if matches!(
                    self.resolve_type(first.clone()),
                    ShahinType::Ref(_, _) | ShahinType::Pointer(_)
                ) {
                    self.add_error(
                        format!(
                            "الدالة '{}' تتوقع مصفوفة كمعامل أول، لكن تم تمرير مرجع؛ لا يمكن تعديل أو قراءة مصفوفة عبر مرجع غير مُفكّ الإشارة",
                            func_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
        }

        // AO-RAW-READ-ELEMENT-TYPE-01 — the legacy mirror of the arena's
        // `infer_raw_read_result_type` (`semantic_arena.rs`).
        //
        // `مصفوفة_احصل` is the raw slot read: the runtime hands back the element, so
        // when the collection's element type is KNOWN and owns nothing, the result of
        // the read IS that element type. `builtin_return_type_name` says `unknown`
        // because the element is not part of the name, and
        // `needs_drop_for_collection_access` fails closed on `Unknown` — so a swap over
        // numbers, `مصفوفة_عين(م، خ1، مصفوفة_احصل(م، أصغر))`, was judged as "storing an
        // owning value" by the guard above. Measured on `.temp/probe61/sort.shahin`
        // (`مصفوفة<عدد>` parameter): arena accepted, this path rejected twice.
        //
        // Owning and unresolved elements keep returning `Unknown`, so the guard stays
        // fail-closed exactly where it was before: this only types the read that the
        // builtin's own contract already guarantees to be Copy.
        let is_raw_read_call =
            matches!(normalized_func_name.as_str(), "مصفوفة_احصل" | "مصفوفه_احصل");
        if is_raw_read_call {
            if let Some(first) = arg_types.first() {
                let collection = self.resolve_type(first.clone());
                let element = match &collection {
                    ShahinType::Array(inner, _) => Some((**inner).clone()),
                    ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => match &**inner {
                        ShahinType::Array(elem, _) => Some((**elem).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(element) = element {
                    let element = self.resolve_type(element);
                    let element_is_concrete =
                        !matches!(element, ShahinType::Unknown | ShahinType::TypeVar(_));
                    if element_is_concrete && !element.needs_drop_for_collection_access() {
                        return element;
                    }
                }
            }
        }

        // Built-in function return types (includes self-host compiler runtime)
        let builtin_type =
            match crate::semantic::builtins::builtin_return_type_name(func_name.as_str()) {
                "void" => ShahinType::Void,
                "number" => ShahinType::Number,
                "float" => ShahinType::Float,
                "string" => ShahinType::Str,
                "char" => ShahinType::Char,
                "boolean" => ShahinType::Boolean,
                "array<number>" => ShahinType::Array(Box::new(ShahinType::Number), None),
                "array<string>" => ShahinType::Array(Box::new(ShahinType::Str), None),
                "pointer" => ShahinType::Pointer(Box::new(ShahinType::Byte)),
                "unknown" => ShahinType::Unknown,
                _ => ShahinType::Unknown,
            };
        builtin_type
    }

    fn analyze_if_expression(&mut self, expr: &IfExpression) -> ShahinType {
        let cond_type = self.analyze_expression(expr.condition.as_ref());

        //eprintln!("DEBUG analyze_if_expression: cond_type={:?}, line={}", cond_type, self.current_line);

        if cond_type != ShahinType::Boolean {
            self.add_error(
                format!("شرط 'اذا' يجب أن يكون منطقي، لكنه {}", cond_type),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        // Take snapshot before branches for control flow analysis
        let before_snap = self.ownership.take_snapshot();

        // Analyze 'then' branch
        self.push_scope();
        self.analyze_block_statement(&expr.consequence);
        let then_snap = self.ownership.take_snapshot();
        self.pop_scope();

        if let Some(alt) = &expr.alternative {
            // Restore state before analyzing else branch
            self.ownership.restore_snapshot(&before_snap);
            self.push_scope();
            self.analyze_statement(alt.as_ref());
            let else_snap = self.ownership.take_snapshot();
            self.pop_scope();

            // Merge branch states for proper ownership tracking
            // Variables moved in both branches stay moved
            // Borrows ended in both branches stay ended
            self.ownership.merge_branch_states(&then_snap, &else_snap);
        } else {
            // If there's no else branch, restore to before state
            // since the then branch might not have executed
            self.ownership.restore_snapshot(&before_snap);
        }

        ShahinType::Void
    }

    fn analyze_while_expression(&mut self, expr: &WhileExpression) -> ShahinType {
        let cond_type = self.analyze_expression(expr.condition.as_ref());

        if cond_type != ShahinType::Boolean {
            self.add_error(
                format!("شرط 'بينما' يجب أن يكون منطقي، لكنه {}", cond_type),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        self.in_loop = true;
        self.push_scope();

        // Validate loop borrows before entering the loop body
        // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): موضع عقدة حلقة طالما الحقيقية.
        let node_span = self.span_of(&expr.span);
        let loop_span = node_span.unwrap_or_else(|| Span::new(0, 0));
        let loop_errors = self
            .ownership
            .validate_loop_borrow(&crate::ownership::Location::from_span(&loop_span));
        for err in loop_errors {
            let span = Self::ownership_error_span(&err);
            self.add_ownership_error(err.to_string(), error_codes::OWN_CANNOT_BORROW, span);
        }

        // AO-LOOP-MOVE-01: the state the body starts from, taken just before the
        // walk so a move made by the body can be told from one already done.
        let body_entry = self.ownership.take_snapshot();
        self.analyze_block_statement(&expr.body);
        self.check_loop_body_moves(&body_entry);
        self.pop_scope();
        self.in_loop = false;

        ShahinType::Void
    }

    fn analyze_if_let_expression(&mut self, expr: &IfLetExpression) -> ShahinType {
        // Analyze the initializer expression
        let init_type = self.analyze_expression(expr.initializer.as_ref());

        // Check if the initializer is an Optional type
        let inner_type = if let Some(inner) = init_type.get_optional_inner() {
            *inner
        } else {
            self.add_error(
                format!(
                    "تعبير 'اذا_دع' يجب أن يُنتج نوع Optional، لكن النوع المُعطى هو: {}",
                    init_type
                ),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
            return ShahinType::Void;
        };

        // The pattern should be a simple identifier (Binding)
        if let Pattern::Binding(name) = &expr.pattern {
            let before_snap = self.ownership.take_snapshot();

            self.push_scope();
            // Add the binding to scope with the inner type of Optional
            let resolved_type = self.resolve_type(inner_type.clone());
            if let Err(e) = self.current_scope().define(name.clone(), resolved_type) {
                self.add_error(
                    e,
                    self.span_of(&expr.span),
                    SemanticErrorType::AlreadyDefined,
                );
            }
            self.analyze_block_statement(&expr.consequence);
            let then_snap = self.ownership.take_snapshot();
            self.pop_scope();

            if let Some(alt) = &expr.alternative {
                self.ownership.restore_snapshot(&before_snap);
                self.push_scope();
                self.analyze_statement(alt.as_ref());
                let else_snap = self.ownership.take_snapshot();
                self.pop_scope();

                self.ownership.merge_branch_states(&then_snap, &else_snap);
            } else {
                // No else branch — restore to before state
                self.ownership.restore_snapshot(&before_snap);
            }
        } else {
            self.add_error(
                format!("النمط في 'اذا_دع' يجب أن يكون معرف بسيط"),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        ShahinType::Void
    }

    fn analyze_while_let_expression(&mut self, expr: &WhileLetExpression) -> ShahinType {
        // Analyze the initializer expression
        let init_type = self.analyze_expression(expr.initializer.as_ref());

        // Check if the initializer is an Optional type
        let inner_type = if let Some(inner) = init_type.get_optional_inner() {
            *inner
        } else {
            self.add_error(
                format!(
                    "تعبير 'بينما_دع' يجب أن يُنتج نوع Optional، لكن النوع المُعطى هو: {}",
                    init_type
                ),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
            return ShahinType::Void;
        };

        // The pattern should be a simple identifier (Binding)
        if let Pattern::Binding(name) = &expr.pattern {
            self.in_loop = true;
            self.push_scope();
            // Add the binding to scope with the inner type of Optional
            let resolved_type = self.resolve_type(inner_type.clone());
            if let Err(e) = self.current_scope().define(name.clone(), resolved_type) {
                self.add_error(
                    e,
                    self.span_of(&expr.span),
                    SemanticErrorType::AlreadyDefined,
                );
            }
            // AO-LOOP-MOVE-01: see `analyze_while_expression`.
            let body_entry = self.ownership.take_snapshot();
            self.analyze_block_statement(&expr.body);
            self.check_loop_body_moves(&body_entry);
            self.pop_scope();
            self.in_loop = false;
        } else {
            self.add_error(
                format!("النمط في 'بينما_دع' يجب أن يكون معرف بسيط"),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        ShahinType::Void
    }

    fn analyze_repeat_expression(&mut self, expr: &RepeatExpression) -> ShahinType {
        self.analyze_expression(expr.count.as_ref());

        self.in_loop = true;
        self.push_scope();
        // AO-LOOP-MOVE-01: see `analyze_while_expression`.
        let body_entry = self.ownership.take_snapshot();
        self.analyze_block_statement(&expr.body);
        self.check_loop_body_moves(&body_entry);
        self.pop_scope();
        self.in_loop = false;

        ShahinType::Void
    }

    fn analyze_array_literal(&mut self, expr: &ArrayLiteral) -> ShahinType {
        if expr.elements.is_empty() {
            return ShahinType::Array(Box::new(ShahinType::Unknown), None);
        }

        let element_type = self.analyze_expression(expr.elements[0].as_ref());

        for (i, elem) in expr.elements.iter().enumerate().skip(1) {
            let elem_type = self.analyze_expression(elem.as_ref());
            if elem_type != element_type {
                self.add_error(
                    format!(
                        "عناصر المصفوفة يجب أن تكون من نفس النوع، تم العثور على {} في الفهرس {}",
                        elem_type, i
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        ShahinType::Array(Box::new(element_type), None)
    }

    fn is_array_new_call_expr(expr: &dyn Expression) -> bool {
        if let Some(call) = expr.as_any().downcast_ref::<CallExpression>() {
            if let Some(ident) = call.function.as_any().downcast_ref::<Identifier>() {
                return matches!(ident.value.as_str(), "مصفوفه_جديده" | "مصفوفة_ج herself");
            }
        }
        false
    }

    fn contains_array_new_call(expr: &dyn Expression) -> bool {
        if Self::is_array_new_call_expr(expr) {
            return true;
        }
        if let Some(call) = expr.as_any().downcast_ref::<CallExpression>() {
            for a in &call.arguments {
                if Self::contains_array_new_call(a.as_ref()) {
                    return true;
                }
            }
        }
        if let Some(arr) = expr.as_any().downcast_ref::<ArrayLiteral>() {
            for e in &arr.elements {
                if Self::contains_array_new_call(e.as_ref()) {
                    return true;
                }
            }
        }
        false
    }

    fn analyze_index_expression(&mut self, expr: &IndexExpression) -> ShahinType {
        let left_type = self.analyze_expression(expr.left.as_ref());
        let index_type = self.analyze_expression(expr.index.as_ref());

        if index_type != ShahinType::Number {
            self.add_error(
                format!("فهرس المصفوفة يجب أن يكون رقم، لكنه {}", index_type),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
        }

        // Check if index is a constant and perform compile-time bounds check
        if let Some(index_val) = self.get_constant_number(&expr.index) {
            if index_val < 0 {
                self.add_error(
                    format!("فهرس المصفوفة يجب أن يكون موجباً، لكنه {}", index_val),
                    self.span_of(&expr.span),
                    SemanticErrorType::InvalidIndex,
                );
            }
            // Note: We can't do full bounds check at compile time without knowing array length
            // Runtime bounds check will be added in codegen
        }

        if let ShahinType::Array(element_type, _) = left_type {
            return *element_type;
        }

        // Allow string indexing - returns number (character code)
        if left_type == ShahinType::Str {
            return ShahinType::Number;
        }

        self.add_error(
            format!("لا يمكن الفهرسة على النوع {}", left_type),
            self.span_of(&expr.span),
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }

    /// Get constant number value if expression is a literal
    fn get_constant_number(&self, expr: &Box<dyn Expression>) -> Option<i64> {
        let any = expr.as_any();
        if let Some(lit) = any.downcast_ref::<IntegerLiteral>() {
            return Some(lit.value);
        }
        None
    }

    fn analyze_slice_expression(&mut self, expr: &SliceExpression) -> ShahinType {
        let array_type = self.analyze_expression(expr.array.as_ref());

        // Check start index type if present
        if let Some(start) = &expr.start {
            let start_type = self.analyze_expression(start.as_ref());
            if start_type != ShahinType::Number {
                self.add_error(
                    format!("بداية الـslice يجب أن تكون رقم، لكن {}", start_type),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        // Check end index type if present
        if let Some(end) = &expr.end {
            let end_type = self.analyze_expression(end.as_ref());
            if end_type != ShahinType::Number {
                self.add_error(
                    format!("نهاية الـslice يجب أن تكون رقم، لكن {}", end_type),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        // Slices return arrays of the same element type
        if let ShahinType::Array(element_type, _) = array_type {
            return ShahinType::Array(element_type, None);
        }

        self.add_error(
            format!("لا يمكن تطبيق slice على النوع {}", array_type),
            self.span_of(&expr.span),
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }

    fn analyze_field_access(&mut self, expr: &FieldAccess) -> ShahinType {
        let object_type = self.analyze_expression(expr.object.as_ref());
        // Track whether the base place is a mutable reference so mutability
        // can propagate through field access (e.g. `م.التيار` on a
        // `&متحرك محلل` place yields a `&متحرك` reference).
        let base_is_mutable = matches!(object_type, ShahinType::Ref(_, true));
        let mut resolved_object = self.resolve_type(object_type.clone());

        // Auto-dereference for field access
        while let ShahinType::Ref(inner, mutable) = resolved_object {
            if mutable {
                // keep mutable flag observable for propagation below
            }
            resolved_object = self.resolve_type(*inner);
        }

        // A typed raw pointer names its pointee: `مؤشر<نقطه>` makes `ع.س` mean
        // `(*ع).س`. Reaching through a raw pointer requires `غير_آمن` (spec
        // 04_ownership.md §3.6), exactly like the explicit `*ع` form.
        if let ShahinType::Pointer(inner) = resolved_object.clone() {
            let pointee = self.resolve_type(*inner);
            if matches!(pointee, ShahinType::Struct(..)) {
                self.require_unsafe_for_raw_pointer(&resolved_object, self.span_of(&expr.span));
                resolved_object = pointee;
            }
        }

        let field_name = &expr.field.value;

        // Struct field access
        if let ShahinType::Struct(struct_name, fields) = &resolved_object {
            if let Some((_, field_type)) = fields.iter().find(|(n, _)| n == field_name) {
                // Propagate mutability from a mutable base place: a field whose
                // declared type is a shared reference becomes mutable when the
                // base is `&متحرك`.
                if base_is_mutable {
                    if let ShahinType::Ref(inner, false) = field_type {
                        return ShahinType::Ref(inner.clone(), true);
                    }
                }
                return field_type.clone();
            } else {
                self.add_error(
                    format!(
                        "الحقل '{}' غير موجود في الهيكل '{}'",
                        field_name, struct_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::UndefinedVariable,
                );
                return ShahinType::Unknown;
            }
        }

        // Type inference for unannotated parameters (TypeVar)
        if let ShahinType::TypeVar(id) = resolved_object {
            // Find which struct has this field
            let mut matches = Vec::new();
            self.for_each_struct(|s_name, s_fields| {
                if s_fields.iter().any(|(f, _)| f == field_name) {
                    matches.push((s_name.to_string(), s_fields.to_vec()));
                }
            });

            if matches.len() == 1 {
                let (s_name, s_fields) = matches[0].clone();
                let s_type = ShahinType::Struct(s_name.clone(), s_fields.clone());
                self.unify(ShahinType::TypeVar(id), s_type, None);

                // Return the field type
                if let Some((_, f_type)) = s_fields.iter().find(|(n, _)| n == field_name) {
                    if base_is_mutable {
                        if let ShahinType::Ref(inner, false) = f_type {
                            return ShahinType::Ref(inner.clone(), true);
                        }
                    }
                    return f_type.clone();
                }
            } else if matches.len() > 1 {
            }
        }

        // Enum variant access (Type.Variant) and instance field access
        let enum_to_check =
            if let Some(ident) = expr.object.as_any().downcast_ref::<Identifier>() {
                let type_name = Self::normalize_arabic_name(&ident.value);
                // Check if this identifier refers to a type (enum name) or a variable
                self.current_scope().get(&type_name)
            } else {
                None
            }
            .or_else(|| {
                // For non-identifier objects or identifiers not found as type names,
                // check if the resolved object type is an Enum
                if let ShahinType::Enum(e_name, _) = &resolved_object {
                    self.get_enum(e_name)
                        .map(|variants| ShahinType::Enum(e_name.clone(), variants))
                } else {
                    None
                }
            });

        if let Some(ShahinType::Enum(e_name, variants)) = enum_to_check {
            if variants.iter().any(|v| v.name == *field_name) {
                return ShahinType::Enum(e_name, variants);
            }
        }

        self.add_error(
            format!(
                "لا يمكن الوصول لحقل '{}' على النوع {}",
                field_name, resolved_object
            ),
            self.span_of(&expr.span),
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }

    fn analyze_struct_literal(&mut self, expr: &StructLiteral) -> ShahinType {
        let struct_type_name = &expr.struct_type.value;
        let normalized_base = Self::normalize_arabic_name(
            struct_type_name.split('<').next().unwrap_or(struct_type_name).trim(),
        );

        // Generic struct literal inference: when a generic struct is used without
        // explicit type parameters, infer them from the field values (and the
        // typed binding, when present). Build an instantiated struct type name
        // like `صندوق<نص>` so codegen can resolve it.
        let is_generic_struct = self.get_generic_struct(&normalized_base).is_some();
        let has_explicit_params = struct_type_name.contains('<');

        let resolved_type = if is_generic_struct && !has_explicit_params {
            let template_fields = self.get_struct(&normalized_base).unwrap_or_default();
            let param_info = self
                .get_generic_struct(&normalized_base)
                .map(|p| p.to_vec())
                .unwrap_or_default();

            // Analyze field values first to obtain concrete types.
            let mut field_value_types: Vec<(String, ShahinType)> = Vec::new();
            for fv in &expr.fields {
                let ft = self.analyze_expression(fv.value.as_ref());
                field_value_types.push((fv.name.value.clone(), ft));
            }

            // Delegate instantiation to the arena authority: compute concrete
            // type names from the inferred substitution, then let the arena build
            // and register the instantiated struct.
            let mut subst: HashMap<usize, ShahinType> = HashMap::new();
            for (fname, ftype) in &template_fields {
                if let Some((_, vt)) = field_value_types.iter().find(|(n, _)| n == fname) {
                    collect_typevar_subst(&mut subst, ftype, vt);
                }
            }
            let mut param_types: Vec<ShahinType> = vec![ShahinType::Unknown; param_info.len()];
            for (i, pi) in param_info.iter().enumerate() {
                if let Some(t) = subst.get(&pi.type_var) {
                    param_types[i] = t.clone();
                }
            }
            let all_inferred = !param_types.is_empty()
                && param_types
                    .iter()
                    .all(|t| !matches!(t, ShahinType::Unknown | ShahinType::TypeVar(_)));
            let struct_name = if all_inferred {
                let params_str = param_types
                    .iter()
                    .map(|t| match t {
                        ShahinType::Struct(name, _) => name.clone(),
                        _ => t.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}<{}>", normalized_base, params_str)
            } else {
                normalized_base.clone()
            };
            // Reuse arena instantiation for the actual substituted fields.
            let instantiated_fields: Vec<(String, ShahinType)> = if struct_name.contains('<') {
                let concrete_names: Vec<String> = param_types
                    .iter()
                    .map(|t| match t {
                        ShahinType::Struct(name, _) => name.clone(),
                        _ => t.to_string(),
                    })
                    .collect();
                let arena_fields = if let Some(arena) = self.arena_for_analysis {
                    unsafe {
                        let res = (*arena).instantiate_generic_struct(&normalized_base, concrete_names.clone());
                        res.map(|(kind, _)| {
                            if let crate::semantic_arena::ArenaTypeKind::Struct(_, f) = kind {
                                f.iter().map(|(fsym, ftid)| {
                                    ((*arena).pool().get(*fsym).to_string(), (*arena).type_id_to_shahin_type(*ftid))
                                }).collect::<Vec<_>>()
                            } else {
                                template_fields.clone()
                            }
                        })
                    }
                } else {
                    None
                };
                arena_fields.unwrap_or_else(|| template_fields.clone())
            } else {
                template_fields.clone()
            };
            if struct_name.contains('<') {
                self.instantiated_struct_types
                    .insert(struct_name.clone(), ShahinType::Struct(struct_name.clone(), instantiated_fields.clone()));
                let type_id = self.get_or_create_type_id_for_instantiated_struct(&struct_name);
                self.instantiated_struct_types_by_id
                    .insert(type_id, ShahinType::Struct(struct_name.clone(), instantiated_fields.clone()));
                // Arena already registered the instantiated struct via
                // `instantiate_generic_struct`; no separate legacy registration.
            }

            ShahinType::Struct(struct_name, instantiated_fields)
        } else {
            self.string_to_type(struct_type_name)
        };

        // TypeVar Flow Audit: Semantic Analysis
        use crate::typevar_audit;
        let semantic_audit = typevar_audit::TypeVarAuditResult::new(
            "Semantic Analysis (struct literal)".to_string(),
            &resolved_type,
        );
        semantic_audit.log();

        // Store the instantiated type for MIR generation
        if let ShahinType::Struct(ref name, ref _fields) = resolved_type {
            if name.contains('<') {
                self.instantiated_struct_types
                    .insert(name.clone(), resolved_type.clone());
                // I11.0.5 Phase 4.4A.2: Also store in canonical map by TypeId
                // Get or create TypeId for this instantiated struct
                let type_id = self.get_or_create_type_id_for_instantiated_struct(name);
                self.instantiated_struct_types_by_id
                    .insert(type_id, resolved_type.clone());

                // TypeVar Flow Audit: Instantiation
                let instantiation_audit = typevar_audit::TypeVarAuditResult::new(
                    "Instantiation (instantiated_struct_types)".to_string(),
                    &resolved_type,
                );
                instantiation_audit.log();
            }
        }

        let (name, struct_fields) = if let ShahinType::Struct(name, fields) = resolved_type {
            // INV-MD40: Check for unresolved TypeVars in struct literal
            use crate::typevar_audit;
            for (field_name, field_type) in &fields {
                if typevar_audit::count_typevars(field_type) > 0 {
                    self.add_error(
                        format!(
                            "Struct literal '{}' has unresolved TypeVar in field '{}'. Specify type parameters explicitly, e.g., {}<T>",
                            struct_type_name, field_name, struct_type_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                    return ShahinType::Unknown;
                }
            }
            (name, fields)
        } else {
            self.add_error(
                format!("النوع '{}' غير معرّف كهيكل", struct_type_name),
                self.span_of(&expr.struct_type.span),
                SemanticErrorType::UndefinedVariable,
            );
            return ShahinType::Unknown;
        };

        // Validate all fields are provided and have correct types
        for field_value in &expr.fields {
            let field_name = &field_value.name.value;
            let field_value_type = self.analyze_expression(field_value.value.as_ref());

            if let Some((_, expected_type)) = struct_fields.iter().find(|(n, _)| n == field_name) {
                // AO-LEGACY-ARRAY-INIT-LENIENT-01: accept `مصفوفة_جديدة(0)` (which
                // yields `مصفوفة<عدد>`) for a field typed `مصفوفة<T>` where T is
                // any non-number type, since there is no typed empty-array literal.
                let lenient_array_init = matches!(expected_type, ShahinType::Array(_, _))
                    && matches!(field_value_type.clone(), ShahinType::Array(inner, _) if matches!(inner.as_ref(), ShahinType::Number));
                let types_compatible = lenient_array_init
                    || self.unify(expected_type.clone(), field_value_type.clone(), None);
                if !types_compatible {
                    self.add_error(
                        format!(
                            "نوع الحقل '{}' (وجد {}) لا يتطابق مع النوع المتوقع '{}' في هيكل '{}'",
                            field_name, field_value_type, expected_type, name
                        ),
                        self.span_of(&field_value.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            } else {
                self.add_error(
                    format!("الحقل '{}' غير موجود في هيكل '{}'", field_name, name),
                    self.span_of(&field_value.name.span),
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        ShahinType::Struct(name, struct_fields)
    }

    // تحليل تعبير الاستعارة (Reference Expression) - مثل: &متغير أو &mut متغير
    fn analyze_reference_expression(&mut self, expr: &ReferenceExpression) -> ShahinType {
        // AO-LEGACY-REBORROW-FALSE-REJECT-01: only a borrow created by THIS
        // expression may be bound to a holder — drop any pending stale id.
        self.last_reference_borrow = None;

        // تحليل التعبير الذي نأخذ استعارة له
        // AO-LEGACY-MUT-BORROW-LIVENESS-01 (#104): borrowing a place is not a
        // USE of it — the borrow rules (`OwnershipSystem::borrow`) judge that
        // question, and firing the new read check here would turn one
        // borrow-conflict diagnostic into two. Mirrors the arena's
        // `suppress_read_access` for path prefixes.
        let saved_read_check = self.suppress_borrow_read_check;
        self.suppress_borrow_read_check = true;
        let inner_type = self.analyze_expression(expr.expression.as_ref());
        self.suppress_borrow_read_check = saved_read_check;

        // التحقق من أن التعبير قابل للاستعارة
        if inner_type == ShahinType::Unknown {
            self.add_error(
                "لا يمكن إنشاء استعارة من تعبير مجهول النوع".to_string(),
                self.span_of(&expr.span),
                SemanticErrorType::TypeMismatch,
            );
            return ShahinType::Unknown;
        }

        // التحقق من قواعد الملكية والاستعارات
        if let Some(ident) = expr.expression.as_any().downcast_ref::<Identifier>() {
            let var_name = &ident.value;

            // Use BorrowKind from ownership.rs
            let borrow_kind = if expr.is_mutable {
                BorrowKind::Mutable
            } else {
                BorrowKind::Shared
            };

            // إضافة الاستعارة مع التحقق من القواعد عبر OwnershipSystem
            let node_span = self.span_of(&expr.span);
            let span = node_span.unwrap_or_else(|| Span::new(0, 0)); // ← موقع #152-18: استعارة صريحة — حكم (بداية سجل + تعارض حي). التحويل بربط مباشر من expr.span
            let local_id = self.get_or_create_local_id(var_name);
            match self.ownership.borrow(local_id, var_name, borrow_kind, span) {
                Ok(borrow_id) => {
                    // Hand the id to the enclosing declaration so it can bind
                    // the holder (see `analyze_var_statement`).
                    self.last_reference_borrow = Some(borrow_id);
                }
                Err(e) => {
                    self.add_ownership_error(
                        format!("خطأ استعارة: {}", e),
                        error_codes::OWN_CANNOT_BORROW,
                        Self::ownership_error_span(&e),
                    );
                }
            }
        }

        // إنشاء نوع الاستعارة (Ref)
        let ref_type = ShahinType::Ref(Box::new(inner_type), expr.is_mutable);


        ref_type
    }

    // تحليل تعبير فك الاستعارة (Dereference) - مثل: *ptr
    fn analyze_dereference_expression(
        &mut self,
        expr: &crate::ast::DereferenceExpression,
    ) -> ShahinType {
        // Handle dereference assignment: *ptr = value
        // This must be handled BEFORE analyzing the inner expression to prevent
        // the assignment handler from overriding the pointer variable's type.
        if let Some(infix) = expr.expression.as_any().downcast_ref::<InfixExpression>() {
            if infix.operator == "=" {
                // Analyze the pointer expression (the target of dereference)
                let ptr_type = self.analyze_expression(infix.left.as_ref());
                // Analyze the right side (the assigned value)
                let _right_type = self.analyze_expression(infix.right.as_ref());
                self.require_unsafe_for_raw_pointer(&ptr_type, self.span_of(&expr.span));
                return match ptr_type {
                    ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                        *inner
                    }
                    _ => {
                        self.add_error(
                            format!("لا يمكن فك الاستعارة من نوع غير مؤشر: {}", ptr_type),
                            self.span_of(&expr.span),
                            SemanticErrorType::CannotDereference,
                        );
                        ShahinType::Unknown
                    }
                };
            }
        }

        // تحليل المؤشر
        let ptr_type = self.analyze_expression(expr.expression.as_ref());
        self.require_unsafe_for_raw_pointer(&ptr_type, self.span_of(&expr.span));

        // يجب أن يكون النوع مؤشر أو استعارة
        match ptr_type {
            ShahinType::Pointer(inner) => {
                *inner
            }
            ShahinType::Ref(inner, _) => {
                *inner
            }
            _ => {
                self.add_error(
                    format!("لا يمكن فك الاستعارة من نوع غير مؤشر: {}", ptr_type),
                    self.span_of(&expr.span),
                    SemanticErrorType::CannotDereference,
                );
                ShahinType::Unknown
            }
        }
    }

    fn require_unsafe_for_raw_pointer(&mut self, pointer_type: &ShahinType, span: Option<Span>) {
        if matches!(pointer_type, ShahinType::Pointer(_)) && self.unsafe_depth == 0 {
            self.add_error(
                "Dereferencing a raw pointer requires an explicit unsafe block".to_string(),
                span,
                SemanticErrorType::InvalidOperation,
            );
        }
    }

    fn analyze_function_literal(&mut self, expr: &FunctionLiteral) -> ShahinType {
        let param_types: Vec<ShahinType> = expr
            .parameters
            .iter()
            .map(|_| ShahinType::Unknown)
            .collect();

        ShahinType::Function(param_types, Box::new(ShahinType::Unknown))
    }

    fn analyze_closure_literal(&mut self, expr: &ClosureLiteral) -> ShahinType {
        // حفظ حالة الالتقاط السابقة لدعم nested closures
        let prev_capture_active = self.closure_capture_active.take();
        let prev_capture_analyzer = self.closure_capture_analyzer.take();
        let prev_is_move = self.closure_is_move;

        // Add parameters to a new scope for the closure body
        self.push_scope();
        // WP-L1a.3: a closure body is its own ownership namespace. Parameters
        // bind here; reads of enclosing locals still resolve outward, so a
        // capture keeps its identity.
        self.var_local_id_scopes.push(HashMap::new());

        // Register closure parameters
        for param in &expr.parameters {
            let param_name = param.name.value.clone();
            let param_type = param
                .param_type
                .as_ref()
                .map(|t| self.string_to_type(&t.value))
                .unwrap_or(ShahinType::Unknown);
            let _ = self
                .current_scope()
                .define(param_name.clone(), param_type.clone());
            let local_id = self.bind_local_id(&param_name);
            // The closure's argument is caller memory, exactly as for a
            // free-function parameter (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01).
            self.byval_param_local_ids.insert(local_id);
            // AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): declare parameters — عرض فقط. التحويل بربط مباشر من param.span
            let node_span = self.span_of(&param.name.span);
            let span = node_span.unwrap_or_else(|| Span::new(0, 0));
            self.ownership.declare_variable_with_type(
                local_id,
                &param_name,
                false,
                &param_type.to_string(),
                span,
            );
        }

        // بدء تتبع المتغيرات الملتقطة من النطاق الخارجي
        self.closure_capture_active = Some(Vec::new());
        self.closure_is_move = expr.is_move;

        // إنشاء محلّل التقاط closures متقدم
        let mut analyzer = ClosureCaptureAnalyzer::new();
        // جمع أسماء المتغيرات من النطاقات الخارجية
        let mut outer_var_names: Vec<String> = Vec::new();
        for scope in self.scopes.iter().rev() {
            for (var_name, _) in &scope.variables {
                if !outer_var_names.contains(var_name) {
                    outer_var_names.push(var_name.clone());
                }
            }
        }
        // إضافة جميع المتغيرات من النطاقات الخارجية كمتغيرات خارجية
        for var_name in &outer_var_names {
            let local_id = self.get_or_create_local_id(var_name);
            analyzer.add_outer_var(local_id);
        }
        self.closure_capture_analyzer = Some(analyzer);

        // A closure body executes when called, outside the lexical unsafe block
        // in which the closure value may have been created.
        let enclosing_unsafe_depth = self.unsafe_depth;
        self.unsafe_depth = 0;
        self.analyze_block_statement(&expr.body);
        self.unsafe_depth = enclosing_unsafe_depth;

        // معالجة المتغيرات الملتقطة بعد تحليل الجسم
        self.closure_is_move = false;
        if let Some(captured_names) = self.closure_capture_active.take() {
            if let Some(mut analyzer) = self.closure_capture_analyzer.take() {
                // تحليل التقاطات باستخدام ClosureCaptureAnalyzer
                let capture_results = analyzer.analyze();
                // بناء خريطة: local_id → CaptureMode للوصول السريع
                let mut mode_map: HashMap<usize, CaptureMode> = HashMap::new();
                for cap in capture_results {
                    mode_map.insert(cap.local_id, cap.mode);
                }

                for name in captured_names {
                    let local_id = self.get_or_create_local_id(&name);
                    // تحديد نمط الالتقاط من خلال المحلّل
                    let mode = mode_map
                        .get(&local_id)
                        .copied()
                        .unwrap_or(CaptureMode::Borrow);
                    // التحقق من صحة الالتقاط عبر نظام الملكية
                    let span = Span::new(0, 0); // ← موقع #152-20: التقاط closures — عرض فقط. لا عقدة موحَّدة للأسماء هنا، لذا sentinel صادق (0,0) بلا اختلاق
                    if let Err(e) = self.ownership.can_capture_in_closure(local_id, mode, span) {
                        // The capture site was never localized; the error's
                        // locations are the (0,0) sentinel, so `display_span`
                        // keeps this an honest absence rather than printing 0:0.
                        let span = Self::ownership_error_span(&e);
                        self.add_ownership_error(e.to_string(), error_codes::OWN_CANNOT_MOVE, span);
                    }
                    // إضافة المتغير الملتقط إلى closure
                    expr.captures
                        .borrow_mut()
                        .push(CapturedVariable { name, mode });
                }
            }
        }

        // Pop the closure parameter scope
        self.var_local_id_scopes.pop();
        self.pop_scope();

        // استعادة حالة الالتقاط السابقة (لدعم nested closures)
        self.closure_capture_active = prev_capture_active;
        self.closure_capture_analyzer = prev_capture_analyzer;
        self.closure_is_move = prev_is_move;

        // Return type from closure's return_type
        let return_type = if let Some(ref ret_type) = expr.return_type {
            // Try to resolve the type from the type context
            let type_str = &ret_type.value;
            match type_str.as_str() {
                "عدد" => ShahinType::Number,
                "نص" => ShahinType::Str,
                "منطقي" => ShahinType::Boolean,
                "فارغ" | "فراغ" => ShahinType::Void,
                _ => ShahinType::Unknown,
            }
        } else {
            // If no return type specified, assume Number
            ShahinType::Number
        };

        // Get parameter types
        let param_types: Vec<ShahinType> = expr
            .parameters
            .iter()
            .map(|_| ShahinType::Unknown)
            .collect();

        // Closures are represented as function types
        ShahinType::Function(param_types, Box::new(return_type))
    }

    fn analyze_match_expression(&mut self, expr: &MatchExpression) -> ShahinType {
        // Analyze the expression being matched
        let matched_type = self.analyze_expression(expr.expression.as_ref());
        let resolved_matched = self.resolve_type(matched_type.clone());


        let mut result_type: Option<ShahinType> = None;
        let mut covered_variants = std::collections::HashSet::new();

        for arm in &expr.arms {
            self.push_scope(); // Scope for pattern bindings

            // Analyze the pattern and bind variables
            self.analyze_pattern(&arm.pattern, &resolved_matched, self.span_of(&arm.span));

            match &arm.pattern {
                Pattern::Wildcard | Pattern::Binding(_) => {}
                Pattern::EnumUnit { variant, .. } | Pattern::EnumTuple { variant, .. } => {
                    covered_variants.insert(variant.clone());
                }
                _ => {}
            }

            // Analyze the consequence in the scope of bindings
            let arm_type = self.analyze_expression(arm.consequence.as_ref());

            // Ensure all arms return the same type
            if let Some(existing_type) = &result_type {
                if !self.unify(existing_type.clone(), arm_type.clone(), None) {
                    self.add_error(
                        format!(
                            "نوع نتيجة غصن الطابق '{}' لا يتطابق مع الأنواع السابقة '{}'",
                            arm_type, existing_type
                        ),
                        self.span_of(&arm.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            } else {
                result_type = Some(arm_type);
            }

            self.pop_scope();
        }

        // Exhaustiveness check and Unreachable pattern detection
        let mut unreachable_arms = Vec::new();
        let mut covered_bools = std::collections::HashSet::new();
        let mut has_catch_all = false;

        for (i, arm) in expr.arms.iter().enumerate() {
            if has_catch_all {
                unreachable_arms.push(i);
                continue;
            }

            match &arm.pattern {
                Pattern::Wildcard | Pattern::Binding(_) => {
                    has_catch_all = true;
                }
                Pattern::BoolLiteral(v) => {
                    if covered_bools.contains(v) {
                        unreachable_arms.push(i);
                    }
                    covered_bools.insert(*v);
                }
                Pattern::EnumUnit { variant, .. } | Pattern::EnumTuple { variant, .. } => {
                    if covered_variants.contains(variant) {
                        unreachable_arms.push(i);
                    }
                    covered_variants.insert(variant.clone());
                }
                Pattern::IntLiteral(_) => {
                    // Int matching is never exhaustive without fallback
                }
                // New patterns - treat as wildcard for now
                Pattern::StrLiteral(_)
                | Pattern::Struct { .. }
                | Pattern::Array { .. }
                | Pattern::Range { .. }
                | Pattern::Or(_) => {
                    has_catch_all = true;
                }
            }
        }

        // Report unreachable arms
        for idx in unreachable_arms {
            self.add_error(
                "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                self.span_of(&expr.arms[idx].span),
                SemanticErrorType::TypeMismatch,
            );
        }

        if !has_catch_all {
            if let ShahinType::Enum(name, variants) = &resolved_matched {
                let missing: Vec<String> = variants
                    .iter()
                    .filter(|v| !covered_variants.contains(&v.name))
                    .map(|v| v.name.clone())
                    .collect();

                if !missing.is_empty() {
                    self.add_error(
                        format!(
                            "تعبير 'طابق' غير شامل للتعداد '{}'. المتغيرات غير المغطاة: {}",
                            name,
                            missing.join("، ")
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            } else if resolved_matched.is_boolean() {
                if covered_bools.len() < 2 {
                    let missing = if covered_bools.contains(&true) {
                        "خطأ"
                    } else {
                        "صح"
                    };
                    self.add_error(
                        format!("تعبير 'طابق' للقيمة المنطقية غير شامل. يفتقد: {}", missing),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            } else {
                // For other types (numbers, strings), require a wildcard
                self.add_error(
                    format!(
                        "تعبير 'طابق' للنوع '{}' يتطلب غصناً شاملاً (wildcard _)",
                        resolved_matched
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        result_type.unwrap_or(ShahinType::Unknown)
    }

    fn analyze_pattern(
        &mut self,
        pattern: &Pattern,
        matched_type: &ShahinType,
        span: Option<Span>,
    ) {
        // AO-LEGACY-PATTERN-BINDING-LOST-01 — the builtins `خيار`/`نتيجه` are
        // spelled as enum patterns by the parser (`parser.rs`: `بعض(ص)` and
        // `لا_شئ` carry `enum_name:"خيار"`, `نجاح(ق)`/`فشل(خ)` carry `نتيجه`),
        // but this layer models those values as `Optional(inner)`, their
        // annotations as `Generic(base, params)`, and a registered generic enum
        // as `Enum("خيار<عدد>", ..)`. `analyze_pattern` only understood
        // `ShahinType::Enum`, so an Option/Result arm's payload name was never
        // declared and a `لا_شئ` arm hit the "requires an enum" reject. Reading
        // the payload from whichever shape the scrutinee actually has keeps the
        // shipping rule set that `match_checker` already applies to the arena
        // path (`Optional` ⇒ بعض/لا_شئ only, `Result` ⇒ نجاح/فشل only, one
        // payload each). `None` means "not a builtin option shape" and the
        // caller keeps the plain-enum behaviour unchanged.
        fn base_of(name: &str) -> &str {
            type_base_name(name)
        }
        fn is_option_name(name: &str) -> bool {
            is_builtin_option_name(name)
        }
        fn is_result_name(name: &str) -> bool {
            is_builtin_result_name(name)
        }
        fn is_some_variant(name: &str) -> bool {
            matches!(name, "بعض" | "some" | "Some")
        }
        fn is_none_variant(name: &str) -> bool {
            matches!(name, "لا_شئ" | "لا" | "none" | "None")
        }
        fn is_ok_variant(name: &str) -> bool {
            matches!(name, "نجاح" | "نجحت" | "ok" | "Ok" | "success")
        }
        fn is_err_variant(name: &str) -> bool {
            matches!(name, "فشل" | "err" | "error" | "Error" | "failure")
        }
        // AO-LEGACY-PATTERN-BINDING-LOST-01: does this pattern name the type the
        // scrutinee actually has? The builtins have more than one accepted
        // spelling — the parser writes the pattern side as `نتيجه` (`parser.rs`:
        // `نجاح`/`فشل` ⇒ `enum_name:"نتيجه"`) while the type side resolves to the
        // hamza form `نتيجة`, and a generic instantiation carries its arguments in
        // the name (`خيار<عدد>`). Measured before this rule existed: 6 otherwise
        // valid arms were rejected as
        // "نمط التعداد 'نتيجه' لا يتطابق مع النوع المطبوق 'نتيجة'". A user enum
        // keeps the exact-name rule; only the documented builtin families fold.
        fn pattern_names_type(enum_name: &str, type_name: &str) -> bool {
            let a = base_of(enum_name);
            let b = base_of(type_name);
            a == b
                || a == type_name
                || b == enum_name
                || (is_option_name(a) && is_option_name(b))
                || (is_result_name(a) && is_result_name(b))
        }
        fn builtin_variant_payloads(
            matched_type: &ShahinType,
            enum_name: &str,
            variant: &str,
        ) -> Option<Vec<ShahinType>> {
            match matched_type {
                ShahinType::Optional(inner) if is_option_name(enum_name) => {
                    if is_some_variant(variant) {
                        Some(vec![(**inner).clone()])
                    } else if is_none_variant(variant) {
                        Some(vec![])
                    } else {
                        None
                    }
                }
                ShahinType::Generic(base, params) if is_option_name(base) => {
                    if is_some_variant(variant) {
                        params.first().cloned().map(|p| vec![p])
                    } else if is_none_variant(variant) {
                        Some(vec![])
                    } else {
                        None
                    }
                }
                ShahinType::Generic(base, params) if is_result_name(base) => {
                    if is_ok_variant(variant) {
                        params.first().cloned().map(|p| vec![p])
                    } else if is_err_variant(variant) {
                        params.get(1).cloned().map(|p| vec![p])
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        match pattern {
            Pattern::Wildcard => {}
            Pattern::Binding(name) => {
                // Bind the matched type to the name
                let _ = self
                    .current_scope()
                    .define(name.clone(), matched_type.clone());
            }
            Pattern::IntLiteral(_) => {
                if !matched_type.is_number() {
                    self.add_error(
                        "نمط الرقم يتطلب تعبير رقمي".to_string(),
                        span,
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
            Pattern::BoolLiteral(_) => {
                if !matched_type.is_boolean() {
                    self.add_error(
                        "نمط منطقي يتطلب تعبير منطقي".to_string(),
                        span,
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
            Pattern::EnumUnit { enum_name, variant } => {
                // AO-LEGACY-PATTERN-BINDING-LOST-01: a builtin none-arm on an
                // `Optional`/`Generic` scrutinee is valid source that lowers and
                // runs; it must not fall into the "requires an enum" reject, which
                // was written when `Enum` was the only shape this function knew.
                if builtin_variant_payloads(matched_type, enum_name, variant).is_some() {
                    // Unit builtins carry no payload — nothing to declare.
                } else if let ShahinType::Enum(e_name, _) = matched_type {
                    if !pattern_names_type(enum_name, e_name) {
                        self.add_error(
                            format!(
                                "نمط التعداد '{}' لا يتطابق مع النوع المطبوق '{}'",
                                enum_name, e_name
                            ),
                            span,
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                } else {
                    self.add_error(
                        "نمط التعداد يتطلب تعبير من نوع تعداد".to_string(),
                        span,
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
            Pattern::EnumTuple {
                enum_name,
                variant,
                bindings,
            } => {
                if let Some(payloads) = builtin_variant_payloads(matched_type, enum_name, variant) {
                    if payloads.len() != bindings.len() {
                        self.add_error(
                            format!(
                                "نمط '{}' يمرِّر {} حمولة/حمولات بالضبط، وجد {}",
                                variant,
                                payloads.len(),
                                bindings.len()
                            ),
                            span,
                            SemanticErrorType::InvalidArgument,
                        );
                    } else {
                        for (i, b_name) in bindings.iter().enumerate() {
                            let _ = self
                                .current_scope()
                                .define(b_name.clone(), payloads[i].clone());
                        }
                    }
                } else if let ShahinType::Enum(e_name, variants) = matched_type {
                    if !pattern_names_type(enum_name, e_name) {
                        self.add_error(
                            format!(
                                "نمط التعداد '{}' لا يتطابق مع النوع المطبوق '{}'",
                                enum_name, e_name
                            ),
                            span,
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                    if let Some(v_info) = variants.iter().find(|v| &v.name == variant) {
                        if v_info.fields.len() != bindings.len() {
                            self.add_error(
                                format!(
                                    "متغير التعداد '{}' يتوقع {} ارتباطات، وجد {}",
                                    variant,
                                    v_info.fields.len(),
                                    bindings.len()
                                ),
                                span,
                                SemanticErrorType::InvalidArgument,
                            );
                        } else {
                            // Bind each field type to the binding name
                            for (i, b_name) in bindings.iter().enumerate() {
                                let (_, f_type) = &v_info.fields[i];
                                let _ = self.current_scope().define(b_name.clone(), f_type.clone());
                            }
                        }
                    }
                }
            }
            // New pattern types - treat as wildcard for now
            Pattern::StrLiteral(_)
            | Pattern::Struct { .. }
            | Pattern::Array { .. }
            | Pattern::Range { .. }
            | Pattern::Or(_) => {
                // These patterns bind the entire value - treat as binding
            }
        }
    }

    fn analyze_await_expression(&mut self, expr: &AwaitExpression) -> ShahinType {
        // Await has no Future/Task typing or suspension-aware MIR lowering yet.
        // Reject it even inside an async declaration; returning the operand type
        // would silently erase the operation's semantics.
        self.add_ownership_error(
            "await is not supported until future/task typing and suspension-safe ownership are implemented".to_string(),
            error_codes::SEM_UNSUPPORTED_ASYNC,
            self.span_of(&expr.span),
        );
        let _ = self.analyze_expression(expr.value.as_ref());
        ShahinType::Unknown
    }

    fn analyze_try_catch_expression(&mut self, expr: &TryCatchExpression) -> ShahinType {
        // Create a new scope for the try block
        self.push_scope();

        // Analyze the try block
        for stmt in &expr.try_block.statements {
            self.analyze_statement(stmt.as_ref());
        }

        // Pop the try scope before entering catch
        self.pop_scope();

        // Add the catch variable to scope - create a new scope for catch block
        self.push_scope();
        let catch_var_name = expr.catch_var.value.clone();
        if let Err(e) = self
            .current_scope()
            .define(catch_var_name.clone(), ShahinType::Str)
        {
            self.add_error(
                e,
                self.span_of(&expr.catch_var.span),
                SemanticErrorType::AlreadyDefined,
            );
        }

        // Analyze the catch block
        for stmt in &expr.catch_block.statements {
            self.analyze_statement(stmt.as_ref());
        }

        // Pop the catch scope
        self.pop_scope();


        // The result type is the type of the try block (or catch block if different)
        // For simplicity, we return Unknown
        ShahinType::Unknown
    }

    fn analyze_throw_expression(&mut self, expr: &ThrowExpression) -> ShahinType {
        // Analyze the value being thrown
        let _value_type = self.analyze_expression(expr.value.as_ref());


        // Throw expression never returns normally, so we return Never type
        // For now, we use Unknown
        ShahinType::Unknown
    }

    /// Analyze the ? operator (question mark - error propagation)
    /// The ? operator can only be used with Result or Option types
    fn analyze_question_expression(&mut self, expr: &QuestionExpression) -> ShahinType {
        // Analyze the inner expression
        let inner_type = self.analyze_expression(expr.expression.as_ref());
        let resolved_type = self.resolve_type(inner_type.clone());


        // Check if the type is Result<T, E> or Option<T>
        // Result: typically named "نتيجة" or "Result" with type parameters
        // Option: typically named "اختر" or "Option" with type parameter
        // Handle both Struct and Enum types (Result/Option can be defined as either)

        // First handle Struct types with type parameters (generic Result/Option)
        if let ShahinType::Struct(name, type_params) = &resolved_type {
            let base_name = if let Some(idx) = name.find('<') {
                name[..idx].trim()
            } else {
                name.as_str()
            };

            // Check if it's Result (نتيجة/Result/nahja) or Option (اختر/Option/ikhtyar)
            let is_result = base_name == "نتيجة" || base_name == "Result" || base_name == "nahja";
            let is_option = base_name == "اختر" || base_name == "Option" || base_name == "ikhtyar";

            if is_result || is_option {
                // Extract the inner type (T from Result<T, E> or Option<T>)
                if !type_params.is_empty() {
                    let (_field_name, inner_t) = type_params[0].clone();
                    return inner_t;
                }
            }
        }

        // Handle Enum types (Result/Option defined as enum without generics)
        if let ShahinType::Enum(name, variants) = &resolved_type {
            let base_name = if let Some(idx) = name.find('<') {
                name[..idx].trim()
            } else {
                name.as_str()
            };

            // Check if it's Result (نتيجة/نتيجه/Result/nahja) or Option (اختر/Option/ikhtyar)
            let is_result = base_name == "نتيجة"
                || base_name == "نتيجه"
                || base_name == "Result"
                || base_name == "nahja";
            let is_option = base_name == "اختر" || base_name == "Option" || base_name == "ikhtyar";

            if is_result || is_option {
                // This is an enum like: enum Result { success(T), failure(E) }
                // Check for typical Result pattern: success + failure
                let has_success = variants
                    .iter()
                    .any(|v| v.name == "نجاح" || v.name == "success");
                let has_failure = variants
                    .iter()
                    .any(|v| v.name == "فشل" || v.name == "failure");

                if has_success && has_failure {
                    // Find the success variant and get its field type
                    if let Some(success_var) = variants
                        .iter()
                        .find(|v| v.name == "نجاح" || v.name == "success")
                    {
                        if let Some((_field_name, inner_t)) = success_var.fields.first() {
                            return inner_t.clone();
                        }
                    }
                }
                // Check for Option pattern: some + none
                let has_some = variants.iter().any(|v| v.name == "بعض" || v.name == "some");
                let has_none = variants.iter().any(|v| v.name == "لا" || v.name == "none");

                if has_some && has_none {
                    if let Some(some_var) = variants
                        .iter()
                        .find(|v| v.name == "بعض" || v.name == "some")
                    {
                        if let Some((_field_name, inner_t)) = some_var.fields.first() {
                            return inner_t.clone();
                        }
                    }
                }
            }
        }

        // Not a Result or Option - report error
        self.add_error(
            format!(
                "خطأ: لا يمكن استخدام ? مع type '{:?}'. ? يمكن فقط مع Result أو Option",
                resolved_type
            ),
            self.span_of(&expr.span),
            SemanticErrorType::TypeMismatch,
        );

        // Return Unknown on error
        ShahinType::Unknown
    }

    fn analyze_method_call(&mut self, expr: &MethodCall) -> ShahinType {
        let object_type = self.analyze_expression(expr.object.as_ref());
        let mut resolved_object = self.resolve_type(object_type.clone());

        // Auto-dereference for method call
        while let ShahinType::Ref(inner, _) = resolved_object {
            resolved_object = self.resolve_type(*inner);
        }

        let method_name = &expr.method.value;

        // Special case: If object is Unknown, check if it's an enum or type name
        // This handles cases like Result.success() or نتيجة.نجاح() where the object is a type, not an instance
        if let ShahinType::Unknown = resolved_object.clone() {
            // Try to find the object name as a type in our type system
            let object_any = expr.object.as_ref().as_any();
            if let Some(ident) = object_any.downcast_ref::<crate::ast::Identifier>() {
                let type_name = ident.value.clone();
                let normalized = Self::normalize_arabic_name(&type_name);

                // Check if it's an enum - clone variants to avoid borrow issues
                let enum_variants = self.get_enum(&normalized);
                if let Some(variants) = enum_variants {
                    if let Some(variant) = variants.iter().find(|v| &v.name == method_name) {
                        // Validate argument count
                        if variant.fields.len() != expr.arguments.len() {
                            self.add_error(
                                format!(
                                    "متغير التعداد '{}::{}' يتوقع {} معاملات، لكن تم تمرير {}",
                                    type_name,
                                    method_name,
                                    variant.fields.len(),
                                    expr.arguments.len()
                                ),
                                self.span_of(&expr.span),
                                SemanticErrorType::InvalidArgument,
                            );
                            return ShahinType::Enum(type_name, variants);
                        }

                        // Validate argument types
                        for (i, arg) in expr.arguments.iter().enumerate() {
                            let arg_type = self.analyze_expression(arg.as_ref());
                            let expected_type = variant.fields[i].1.clone();

                            if !self.unify(expected_type.clone(), arg_type.clone(), None) {
                                self.add_error(
                                    format!(
                                        "المعامل {} لمنشئ '{}::{}' غير متطابق: يتوقع {} وجد {}",
                                        i + 1,
                                        type_name,
                                        method_name,
                                        expected_type,
                                        arg_type
                                    ),
                                    self.span_of(&expr.span),
                                    SemanticErrorType::TypeMismatch,
                                );
                            }
                        }

                        return ShahinType::Enum(type_name, variants);
                    }
                }
            }
        }

        // Handle enum types (for enum constructors like Result.success())
        if let ShahinType::Enum(enum_name, variants) = &resolved_object {
            // This is an enum type being used - look for variant constructor
            if let Some(variant) = variants.iter().find(|v| &v.name == method_name) {
                // Validate argument count
                if variant.fields.len() != expr.arguments.len() {
                    self.add_error(
                        format!(
                            "متغير التعداد '{}::{}' يتوقع {} معاملات، لكن تم تمرير {}",
                            enum_name,
                            method_name,
                            variant.fields.len(),
                            expr.arguments.len()
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::InvalidArgument,
                    );
                    return ShahinType::Enum(enum_name.clone(), variants.clone());
                }

                // Validate argument types
                for (i, arg) in expr.arguments.iter().enumerate() {
                    let arg_type = self.analyze_expression(arg.as_ref());
                    let (_, expected_type) = &variant.fields[i];

                    if !self.unify(expected_type.clone(), arg_type.clone(), None) {
                        self.add_error(
                            format!(
                                "المعامل {} لمنشئ '{}::{}' غير متطابق: يتوقع {} وجد {}",
                                i + 1,
                                enum_name,
                                method_name,
                                expected_type,
                                arg_type
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }

                return ShahinType::Enum(enum_name.clone(), variants.clone());
            } else {
                self.add_error(
                    format!(
                        "المتغير '{}' غير موجود في التعداد '{}'",
                        method_name, enum_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        if let ShahinType::Struct(full_name, _struct_fields) = &resolved_object {
            // Extract base name if it's a generic instantiation like Vector<int>
            let base_name = if let Some(idx) = full_name.find('<') {
                full_name[..idx].trim()
            } else {
                full_name.as_str()
            };

            // First check struct methods (traditional methods)
            if let Some((param_types, ret_type)) = self.get_struct_method(base_name, method_name) {

                // If it's a generic struct, we might need to instantiate the method types
                // based on the type parameters used for this struct instance.
                let (inst_params, inst_ret) = if let Some(tp_info) =
                    self.get_generic_struct(base_name)
                {
                    // Extract actual params from the full_name
                    if let (Some(start), Some(end)) = (full_name.find('<'), full_name.rfind('>')) {
                        let params_str = &full_name[start + 1..end];
                        // Split params
                        let mut actual_params = Vec::new();
                        for p_str in params_str.split(',') {
                            actual_params.push(self.string_to_type(p_str.trim()));
                        }

                        if actual_params.len() == tp_info.len() {
                            let mut subst = HashMap::new();
                            for (i, info) in tp_info.iter().enumerate() {
                                {
                                    let id = info.type_var;
                                    subst.insert(id, actual_params[i].clone());
                                }
                            }
                            let s_params = param_types
                                .iter()
                                .map(|t| self.apply_subst(t.clone(), &subst))
                                .collect();
                            let s_ret = self.apply_subst(ret_type.clone(), &subst);

                            // Record required instantiation for monomorphization
                            let full_method_key = format!("{}#{}", base_name, method_name);
                            let mut concrete_types = Vec::new();
                            for p_str in params_str.split(',') {
                                let ty = self.string_to_type(p_str.trim());
                                concrete_types.push(self.resolve_type(ty));
                            }

                            if !concrete_types.is_empty() {
                                self.required_instantiations
                                    .entry(full_method_key)
                                    .or_insert_with(|| HashSet::new())
                                    .insert(concrete_types);
                            }

                            (s_params, s_ret)
                        } else {
                            (param_types.clone(), ret_type.clone())
                        }
                    } else {
                        (param_types.clone(), ret_type.clone())
                    }
                } else {
                    (param_types.clone(), ret_type.clone())
                };

                // Validate arguments
                for (i, arg) in expr.arguments.iter().enumerate() {
                    let mut arg_type = self.analyze_expression(arg.as_ref());
                    if i < inst_params.len()
                        && matches!(inst_params[i], ShahinType::Array(_, _))
                        && Self::contains_array_new_call(arg.as_ref())
                    {
                        arg_type = inst_params[i].clone();
                    }
                    if i < inst_params.len() {
                        if !self.unify(inst_params[i].clone(), arg_type.clone(), None)
                            && !self.coerce_mut_ref_argument(&inst_params[i], &arg_type)
                        {
                            let resolved_p = self.resolve_type(inst_params[i].clone());
                            let resolved_a = self.resolve_type(arg_type);
                            self.add_error(
                                format!(
                                    "المعامل {} للطريقة '{}.{}' يتوقع نوع '{}'، لكن تم تمرير '{}'",
                                    i + 1,
                                    full_name,
                                    method_name,
                                    resolved_p,
                                    resolved_a
                                ),
                                self.span_of(&expr.span),
                                SemanticErrorType::TypeMismatch,
                            );
                        }
                    }
                }

                return inst_ret;
            }

            // Check trait implementations (Static Dispatch)
            let mut found_trait_method = None;
            self.for_each_trait_impl(|trait_name, impls_for_trait| {
                if found_trait_method.is_some() {
                    return;
                }
                if let Some((_origin, methods)) = impls_for_trait.get(base_name) {
                    if let Some((_params, _ret)) = methods.get(method_name) {
                        found_trait_method = Some((
                            trait_name.to_string(),
                            full_name.clone(),
                            method_name.clone(),
                        ));
                    }
                }
            });

            if let Some((trait_name, struct_full_name, method_name)) = found_trait_method {
                // Register the trait method call for IR generation
                let _mangled_name =
                    format!("trait_{}_{}_{}", trait_name, struct_full_name, method_name);
                // Validate arguments
                for arg in &expr.arguments {
                    self.analyze_expression(arg.as_ref());
                }
                return ShahinType::Unknown;
            }

            // Method not found for Struct
            self.add_error(
                format!(
                    "الطريقة '{}' غير موجودة في الهيكل '{}' ولا في سماته",
                    method_name, full_name
                ),
                self.span_of(&expr.span),
                SemanticErrorType::UndefinedVariable,
            );
            return ShahinType::Unknown;
        }

        if let ShahinType::TypeVar(id) = &resolved_object {
            // I11.0.5 Phase 4.4B.2.1: Try canonical trait resolution with fallback
            let resolved = self
                .with_arena(|arena| {
                    if arena.get_symbol_trait_info_registry().is_empty() {
                        return None;
                    }
                    crate::trait_resolution::resolve_typevar_method_canonical_with_lookup(
                        *id,
                        method_name,
                        &self.type_bounds,
                        arena.get_symbol_trait_info_registry(),
                        &arena.symbols,
                    )
                })
                .flatten();

            let resolved = if let Some(r) = resolved {
                r
            } else {
                // I11.0.5 Phase 4.4A.1: Test fallback for legacy resolution
                #[cfg(test)]
                {
                    let trait_registry = if let Some(arena) = self.arena_for_analysis {
                        unsafe { (*arena).get_trait_registry().clone() }
                    } else {
                        self.pending_traits
                            .iter()
                            .map(|(n, t)| (n.clone(), t.clone()))
                            .collect()
                    };
                    match crate::trait_resolution::resolve_typevar_method(
                        *id,
                        method_name,
                        &self.type_bounds,
                        &trait_registry,
                    ) {
                        Some(r) => r,
                        None => {
                            self.add_error(
                                format!(
                                    "الطريقة '{}' غير موجودة في حدود النوع المتغير",
                                    method_name
                                ),
                                self.span_of(&expr.span),
                                SemanticErrorType::UndefinedVariable,
                            );
                            return ShahinType::Unknown;
                        }
                    }
                }
                #[cfg(not(test))]
                {
                    self.add_error(
                        format!(
                            "الطريقة '{}' غير موجودة في حدود النوع المتغير - Arena required for canonical resolution",
                            method_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::UndefinedVariable,
                    );
                    return ShahinType::Unknown;
                }
            };

            let param_types: Vec<ShahinType> = resolved.param_types;
            let return_type = resolved.return_type;

            // Validate arguments against trait method signature
            for (i, arg) in expr.arguments.iter().enumerate() {
                let mut arg_type = self.analyze_expression(arg.as_ref());
                if i < param_types.len()
                    && matches!(param_types[i], ShahinType::Array(_, _))
                    && Self::contains_array_new_call(arg.as_ref())
                {
                    arg_type = param_types[i].clone();
                }
                if i < param_types.len() {
                    if !self.unify(param_types[i].clone(), arg_type.clone(), None) {
                        // Error reported by unify
                    }
                } else {
                    self.add_error(
                        format!(
                            "عدد المعاملات غير صحيح للطريقة '{}'. يتوقع {}، تم تمرير {}",
                            method_name,
                            param_types.len(),
                            expr.arguments.len()
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }

            return return_type;
        }

        // Final fallback for cases not handled above
        self.add_error(
            format!(
                "لا يمكن استدعاء طريقة '{}' على النوع '{}'",
                method_name, resolved_object
            ),
            self.span_of(&expr.span),
            SemanticErrorType::InvalidOperation,
        );
        ShahinType::Unknown
    }

    fn analyze_enum_constructor(&mut self, expr: &EnumConstructor) -> ShahinType {
        let full_name = &expr.enum_name.value;
        let method_name = &expr.variant_name.value;


        // Resolve the type of the name (could be Enum, or Struct/Generic Struct)
        let resolved_type = self.string_to_type(full_name);

        match resolved_type {
            ShahinType::Enum(name, variants) => {
                if let Some(variant) = variants.iter().find(|v| &v.name == method_name) {
                    // Validate argument count
                    if variant.fields.len() != expr.arguments.len() {
                        self.add_error(
                            format!(
                                "متغير التعداد '{}::{}' يتوقع {} معاملات، لكن تم تمرير {}",
                                full_name,
                                method_name,
                                variant.fields.len(),
                                expr.arguments.len()
                            ),
                            self.span_of(&expr.span),
                            SemanticErrorType::InvalidArgument,
                        );
                        return ShahinType::Enum(name, variants);
                    }

                    // Validate argument types
                    for (i, arg) in expr.arguments.iter().enumerate() {
                        let arg_type = self.analyze_expression(arg.as_ref());
                        let (_, expected_type) = &variant.fields[i];

                        if !self.unify(expected_type.clone(), arg_type.clone(), None) {
                            self.add_error(
                                format!(
                                    "المعامل {} لمنشئ '{}::{}' غير متطابق: يتوقع {} وجد {}",
                                    i + 1,
                                    full_name,
                                    method_name,
                                    expected_type,
                                    arg_type
                                ),
                                self.span_of(&expr.span),
                                SemanticErrorType::TypeMismatch,
                            );
                        }
                    }

                    return ShahinType::Enum(name, variants);
                } else {
                    self.add_error(
                        format!(
                            "المتغير '{}' غير موجود في التعداد '{}'",
                            method_name, full_name
                        ),
                        self.span_of(&expr.span),
                        SemanticErrorType::UndefinedVariable,
                    );
                }
            }
            ShahinType::Struct(s_full_name, _) => {
                // Extract base name if it's a generic instantiation
                let base_name = if let Some(idx) = s_full_name.find('<') {
                    s_full_name[..idx].trim()
                } else {
                    s_full_name.as_str()
                };

                // Check for static method in struct_methods
                if let Some((param_types, ret_type)) =
                    self.get_struct_method(base_name, method_name)
                {
                    // For static methods, we also need to apply generic substitutions
                    let (inst_params, inst_ret) =
                        if let Some(tp_info) = self.get_generic_struct(base_name) {
                            if let (Some(start), Some(end)) =
                                (s_full_name.find('<'), s_full_name.rfind('>'))
                            {
                                let params_str = &s_full_name[start + 1..end];
                                let mut actual_params = Vec::new();
                                for p_str in params_str.split(',') {
                                    actual_params.push(self.string_to_type(p_str.trim()));
                                }

                                if actual_params.len() == tp_info.len() {
                                    let mut subst = HashMap::new();
                                    for (i, info) in tp_info.iter().enumerate() {
                                        {
                                            let id = info.type_var;
                                            subst.insert(id, actual_params[i].clone());
                                        }
                                    }
                                    let s_params = param_types
                                        .iter()
                                        .map(|t| self.apply_subst(t.clone(), &subst))
                                        .collect();
                                    let s_ret = self.apply_subst(ret_type.clone(), &subst);
                                    (s_params, s_ret)
                                } else {
                                    (param_types.clone(), ret_type.clone())
                                }
                            } else {
                                (param_types.clone(), ret_type.clone())
                            }
                        } else {
                            (param_types.clone(), ret_type.clone())
                        };

                    // Validate arguments
                    for (i, arg) in expr.arguments.iter().enumerate() {
                        let arg_type = self.analyze_expression(arg.as_ref());
                        if i < inst_params.len() {
                            if !self.unify(inst_params[i].clone(), arg_type.clone(), None) {
                                self.add_error(
                                    format!(
                                        "المعامل {} للطريقة الثابتة '{}.{}' غير متطابق",
                                        i + 1,
                                        s_full_name,
                                        method_name
                                    ),
                                    self.span_of(&expr.span),
                                    SemanticErrorType::TypeMismatch,
                                );
                            }
                        }
                    }

                    return inst_ret;
                }

                self.add_error(
                    format!(
                        "الطريقة الثابتة '{}' غير موجودة في الهيكل '{}'",
                        method_name, s_full_name
                    ),
                    self.span_of(&expr.span),
                    SemanticErrorType::UndefinedVariable,
                );
            }
            _ => {
                self.add_error(
                    format!("النوع '{}' غير معرّف أو لا يدعم الوصول عبر '::'", full_name),
                    self.span_of(&expr.span),
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        ShahinType::Unknown
    }

    fn analyze_enum_variant_access(&mut self, expr: &EnumVariantAccess) -> ShahinType {
        let enum_name = &expr.enum_type.value;
        let variant_name = &expr.variant.value;

        if let Some(ShahinType::Enum(name, variants)) = self.current_scope().get(enum_name) {
            if let Some(variant) = variants.iter().find(|v| &v.name == variant_name) {
                if !variant.fields.is_empty() {
                    self.add_error(
                        format!(
                            "المتغير '{}::{}' يتطلب بيانات ولا يمكن الوصول إليه كقيمة مفردة",
                            enum_name, variant_name
                        ),
                        self.span_of(&expr.enum_type.span),
                        SemanticErrorType::InvalidOperation,
                    );
                }
                return ShahinType::Enum(name, variants);
            } else {
                self.add_error(
                    format!(
                        "المتغير '{}' غير موجود في التعداد '{}'",
                        variant_name, enum_name
                    ),
                    self.span_of(&expr.enum_type.span),
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        ShahinType::Unknown
    }
}

// ==================== Tests ====================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler_session::CompilerSession;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::source_manager::{FileId, SourceSpan};
    use crate::token::Token;

    fn analyze_source_for_async_gate(source: &str) -> SemanticAnalyzer {
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(Lexer::new(source), &mut session, FileId::new());
        let program = parser.parse_program();
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&program);
        analyzer
    }

    /// AO-SEMANTIC-FABRICATED-SPAN-01 (#147): same drive as
    /// `analyze_source_for_async_gate`, but with the exact source text
    /// registered as the span authority — the CLI legacy route contract
    /// (`main.rs`, `with_span_source`).
    fn analyze_source_with_span_source(source: &str) -> SemanticAnalyzer {
        let file_id = FileId::new();
        let mut sm = crate::source_manager::SourceManager::new();
        sm.add_file_with_id(
            file_id,
            std::path::PathBuf::from("probe.sha"),
            source.to_string(),
        );
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(Lexer::new(source), &mut session, file_id);
        let program = parser.parse_program();
        let mut analyzer = SemanticAnalyzer::new().with_span_source(std::rc::Rc::new(sm));
        analyzer.analyze(&program);
        analyzer
    }

    fn e30012_diagnostics(analyzer: &SemanticAnalyzer) -> Vec<crate::diagnostic::Diagnostic> {
        analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .filter(|d| d.code == error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET)
            .cloned()
            .collect()
    }

    /// #147 criterion 1: with the source text injected, the unsupported
    /// indexed-field store (E30012) reports at the assignment node's REAL
    /// (line, column) — line 3, column 5 — not the old fabricated
    /// `(current_line, 1)` root.
    #[test]
    fn d3_e30012_reports_at_real_node_position_with_injected_source() {
        let source = "دالة ف() {\n    متغير ج = [1, 2, 3]\n    ج[0].ح = 5\n}\nف()\n";
        let analyzer = analyze_source_with_span_source(source);
        let diags = e30012_diagnostics(&analyzer);
        assert!(
            !diags.is_empty(),
            "E30012 must fire for a field store through a non-struct array element"
        );
        for d in &diags {
            let span = d
                .primary_span
                .as_ref()
                .expect("injected source must yield a real primary_span, never a fabricated one");
            assert_eq!(
                (span.start.line, span.start.column),
                (3, 5),
                "the position is the assignment node's own (line 3, column 5), \
                 measured witness `.temp/slice147/e30012_infn.out`"
            );
        }
    }

    /// #147 criterion 1 (honest-absence half): without an injected source
    /// there is NO text to resolve against, so the diagnostic carries no
    /// position at all. The old root invented `(current_line, 1)` here —
    /// the pattern contract D-3 §4 forbids.
    #[test]
    fn d3_e30012_has_no_position_without_span_source() {
        let source = "دالة ف() {\n    متغير ج = [1, 2, 3]\n    ج[0].ح = 5\n}\nف()\n";
        let analyzer = analyze_source_for_async_gate(source);
        let diags = e30012_diagnostics(&analyzer);
        assert!(
            !diags.is_empty(),
            "the verdict is position-independent: E30012 still fires without a resolver"
        );
        for d in &diags {
            assert!(
                d.primary_span.is_none(),
                "no injected source must mean NO position (honest absence), \
                 not an invented (current_line, 1); got {:?}",
                d.primary_span
            );
        }
    }

    // ── AO-SEMANTIC-BOOKKEEPING-SPAN-01 (#152): internal ledger positions ──
    //
    // The ledger writes (borrow starts, last-use tails, declaration records)
    // used to receive `(current_line, 1)` — inside a function body
    // `current_line` is frozen at the top-level statement count, so every
    // record landed on the same invented line. They now receive the node's
    // real span via `span_of`, with the ownership system's documented
    // honest-absence sentinel (0,0) (`Location::dummy`) when no source text
    // was injected. The mutation-while-borrowed message embeds the ledger's
    // borrow line (`get_borrow_location`), which makes the recorded position
    // observable without exposing internals.

    fn mutation_while_borrowed_diags(
        analyzer: &SemanticAnalyzer,
    ) -> Vec<crate::diagnostic::Diagnostic> {
        analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .filter(|d| d.message.contains("بينما توجد استعارة نشطة"))
            .cloned()
            .collect()
    }

    fn embedded_borrow_line(d: &crate::diagnostic::Diagnostic) -> usize {
        let marker = "استعارة في السطر ";
        let tail = d
            .message
            .split(marker)
            .nth(1)
            .expect("the message embeds the ledger borrow line");
        tail.split(')')
            .next()
            .unwrap()
            .trim()
            .parse()
            .expect("the embedded line is a number")
    }

    /// #152 criterion: with the source injected, the explicit-borrow ledger
    /// record (`analyze_reference_expression` → `ownership.borrow`) carries
    /// the REAL line of the `&س` expression — not the frozen
    /// `(current_line, 1)` root, which said line 1 for this program.
    /// Witness: `.temp/slice152/probe_min.out` on binary `dc22cc96…`.
    #[test]
    fn bookkeeping_borrow_ledger_line_is_the_real_reference_expression_line() {
        let source = "دالة الرئيسية() -> عدد {\n    متغير س = 5\n    متغير ع = &س\n    س = 7\n    رجع 0\n}\n";
        let analyzer = analyze_source_with_span_source(source);
        let diags = mutation_while_borrowed_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "the mutation-while-borrowed verdict must fire exactly once, got {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        let byte = source.find("&س").expect("the borrow expression is present");
        let real_line = source[..byte].matches('\n').count() + 1;
        assert_eq!(real_line, 3, "fixture witness: the borrow sits on line 3");
        assert_eq!(
            embedded_borrow_line(&diags[0]),
            real_line,
            "the ledger must record the borrow node's real line, not the removed \
             fabricated (current_line, 1) root"
        );
    }

    /// #152 honest-absence + verdict-stability half: without an injected
    /// source the ledger records the documented (0,0) sentinel — never the
    /// fabricated `current_line` (which was 1 here) — and the accept/reject
    /// verdict is identical with and without positions.
    #[test]
    fn bookkeeping_borrow_ledger_without_span_source_is_honest_zero_and_verdict_unchanged() {
        let source = "دالة الرئيسية() -> عدد {\n    متغير س = 5\n    متغير ع = &س\n    س = 7\n    رجع 0\n}\n";
        let with = analyze_source_with_span_source(source);
        let without = analyze_source_for_async_gate(source);
        let diags_with = mutation_while_borrowed_diags(&with);
        let diags_without = mutation_while_borrowed_diags(&without);
        assert_eq!(diags_with.len(), 1);
        assert_eq!(
            diags_without.len(),
            1,
            "the verdict is position-independent: the same rejection without a resolver"
        );
        assert_eq!(diags_with[0].code, diags_without[0].code);
        assert_eq!(
            embedded_borrow_line(&diags_without[0]),
            0,
            "no injected source must mean the documented (0,0) absence sentinel \
             (Location::dummy), not an invented current_line position"
        );
    }

    /// #152: the call-argument borrow door (`analyze_call_expression` →
    /// `analyze_reference_expression` → `ownership.borrow` on an `&ident`
    /// argument) records the argument node's real source position, not the
    /// removed fabricated `(current_line, 1)` root.
    ///
    /// Restated for #104 (AO-LEGACY-MUT-BORROW-LIVENESS-01 §6.3): a call
    /// argument's explicit borrow lasts only for the call, so a mutation after
    /// the call is legal and the old fixture's single verdict is now zero by
    /// design. The ledger record is therefore observed *while it is still
    /// live*: the second argument of the same call conflicts with the first,
    /// and the conflict message embeds the first borrow's full recorded span
    /// (`line:col-line:col`). A fabricated root would print `line:1-line:1`.
    #[test]
    fn bookkeeping_call_argument_borrow_ledger_line_is_real() {
        let source = "دالة اقرأ(ع: &عدد) -> عدد { رجع *ع }\n\
دالة قارن(أ: &متحرك عدد, ب: &عدد) -> عدد { رجع *أ + *ب }\n\
دالة الرئيسية() -> عدد {\n    متغير س = 5\n    اقرأ(&س)\n    س = 7\n    قارن(&متحرك س, &س)\n    رجع 0\n}\n";
        let analyzer = analyze_source_with_span_source(source);

        // #104 pin: the call-duration borrow ended with the call at line 5.
        assert_eq!(
            mutation_while_borrowed_diags(&analyzer).len(),
            0,
            "#104: a mutation after a call-duration `&` argument is legal"
        );

        let conflicts: Vec<crate::diagnostic::Diagnostic> = analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .filter(|d| d.message.contains("بينما يوجد اقتراض متغير في"))
            .cloned()
            .collect();
        assert_eq!(
            conflicts.len(),
            1,
            "expected exactly one shared-over-mutable conflict, got {:?}",
            conflicts.iter().map(|d| &d.message).collect::<Vec<_>>()
        );

        let marker = "بينما يوجد اقتراض متغير في ";
        let embedded = conflicts[0]
            .message
            .split(marker)
            .nth(1)
            .and_then(|tail| tail.split(" (محاولة").next())
            .expect("the conflict message embeds the existing borrow span");
        let mut parts = embedded.split(':');
        let start_line: usize = parts
            .next()
            .and_then(|s| s.trim().parse().ok())
            .expect("the embedded span starts with a line");
        let start_column: usize = parts
            .next()
            .and_then(|s| s.split('-').next())
            .and_then(|s| s.trim().parse().ok())
            .expect("the embedded span carries a column");

        let byte = source
            .find("&متحرك س")
            .expect("the first argument is present");
        let real_line = source[..byte].matches('\n').count() + 1;
        assert_eq!(real_line, 7, "fixture witness: the argument sits on line 7");
        assert_eq!(
            start_line, real_line,
            "the call-argument borrow ledger must carry the argument's real line"
        );
        assert!(
            start_column > 1,
            "the recorded borrow must carry a real column, not the fabricated \
             column-1 root (got {start_column} in {embedded})"
        );
    }

    /// #152 owner condition 4 (unit level): converting ledger positions must
    /// not change accept/reject. The full error-code multiset of each program
    /// is identical with and without the injected span source; only the
    /// embedded position text differs. The corpus-level arbiter is the G2
    /// verdict comparison (136/10/0 against `verdict3_post147.tsv`).
    #[test]
    fn bookkeeping_position_conversion_does_not_change_the_verdict_set() {
        let sources = [
            "دالة الرئيسية() -> عدد {\n    متغير س = 5\n    متغير ع = &س\n    س = 7\n    رجع 0\n}\n",
            "دالة اقرأ(ع: &عدد) -> عدد { رجع *ع }\nدالة الرئيسية() -> عدد {\n    متغير س = 5\n    اقرأ(&س)\n    س = 7\n    رجع 0\n}\n",
        ];
        let error_codes_of = |a: &SemanticAnalyzer| -> Vec<String> {
            let mut v: Vec<String> = a
                .diagnostics()
                .diagnostics()
                .iter()
                .filter(|d| d.severity == crate::diagnostic::Severity::Error)
                .map(|d| format!("{:?}", d.code))
                .collect();
            v.sort();
            v
        };
        for source in sources {
            let with = analyze_source_with_span_source(source);
            let without = analyze_source_for_async_gate(source);
            assert_eq!(
                error_codes_of(&with),
                error_codes_of(&without),
                "ledger positions must not change the verdict set for:\n{source}"
            );
        }
    }

    // ── #153 (M3): enum discriminant diagnostics carry real positions ──
    //
    // The parser used to build the enum name, each variant name and each
    // variant node with `SourceSpan::default()`, so the discriminant
    // diagnostics' `span_of(&variant.name.span)` always returned `None` and
    // the "real position" half of the fix was inert. The parser now records
    // those spans; the position is real when a source is injected and
    // honestly absent when it is not.

    fn enum_discriminant_diags(analyzer: &SemanticAnalyzer) -> Vec<crate::diagnostic::Diagnostic> {
        analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .filter(|d| d.message.contains("لمتغير التعداد"))
            .cloned()
            .collect()
    }

    const ENUM_DUPLICATE_DISCRIMINANT: &str =
        "نوع لون {\n    أحمر = 1,\n    أخضر = 1,\n}\nدالة ف() {}\n";

    #[test]
    fn enum_duplicate_discriminant_reports_the_real_variant_position() {
        let analyzer = analyze_source_with_span_source(ENUM_DUPLICATE_DISCRIMINANT);
        let diags = enum_discriminant_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "one duplicate discriminant must yield exactly one diagnostic, got {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        let span = diags[0]
            .primary_span
            .as_ref()
            .expect("injected source must resolve the variant name to a real position");
        assert_eq!(
            (span.start.line, span.start.column),
            (3, 5),
            "the position must be the second variant's own name (line 3, column 5), \
             not a fabricated root"
        );
    }

    #[test]
    fn enum_duplicate_discriminant_without_source_has_no_position() {
        let analyzer = analyze_source_for_async_gate(ENUM_DUPLICATE_DISCRIMINANT);
        let diags = enum_discriminant_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "the verdict is position-independent: the duplicate is still rejected"
        );
        assert!(
            diags[0].primary_span.is_none(),
            "no injected source must mean NO position (honest absence), got {:?}",
            diags[0].primary_span
        );
    }

    const ENUM_IMPLICIT_CONFLICT: &str =
        "نوع درجة {\n    منخفض = 1,\n    صفر = 0,\n    أول,\n}\nدالة ف() {}\n";

    #[test]
    fn enum_implicit_discriminant_conflict_reports_the_real_variant_position() {
        let analyzer = analyze_source_with_span_source(ENUM_IMPLICIT_CONFLICT);
        let diags = enum_discriminant_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "the implicit variant that reuses 1 must be rejected exactly once, got {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        let span = diags[0]
            .primary_span
            .as_ref()
            .expect("injected source must resolve the conflicting variant's real position");
        assert_eq!(
            (span.start.line, span.start.column),
            (4, 5),
            "the position must be the implicit variant's own name (line 4, column 5)"
        );
    }

    const ENUM_EXPLICIT_AFTER_IMPLICIT: &str =
        "نوع علم {\n    أول,\n    ثاني = 0,\n}\nدالة ف() {}\n";

    #[test]
    fn enum_explicit_value_reusing_an_earlier_implicit_one_is_rejected() {
        // `أول` takes 0 implicitly; `ثاني = 0` reuses it. The explicit branch
        // used to see an empty `used_discriminants` because implicit values were
        // never recorded, so this shape was accepted on both routes.
        let analyzer = analyze_source_with_span_source(ENUM_EXPLICIT_AFTER_IMPLICIT);
        let diags = enum_discriminant_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "the explicit variant reusing an implicit 0 must be rejected exactly once, got {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        let span = diags[0]
            .primary_span
            .as_ref()
            .expect("injected source must resolve the explicit variant's real position");
        assert_eq!(
            (span.start.line, span.start.column),
            (3, 5),
            "the position must be the explicit variant's own name (line 3, column 5)"
        );
    }

    const ENUM_IMPLICIT_LANDS_ON_EXISTING: &str =
        "نوع ت {\n    أ = 2,\n    ب = 1,\n    ج,\n}\nدالة ف() {}\n";

    #[test]
    fn enum_implicit_value_landing_on_an_existing_one_is_rejected() {
        // `أ = 2` then `ب = 1` rewinds the implicit counter to 2, so `ج` (implicit)
        // collides with `أ`. This is the reachable case for the implicit branch:
        // a descending explicit value puts the next implicit value back on a slot.
        let analyzer = analyze_source_with_span_source(ENUM_IMPLICIT_LANDS_ON_EXISTING);
        let diags = enum_discriminant_diags(&analyzer);
        assert_eq!(
            diags.len(),
            1,
            "the implicit `ج` landing on 2 must be rejected exactly once, got {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        assert!(
            diags[0].message.contains("تضارب في القيمة المميزة"),
            "the implicit branch reports a conflict, not a duplicate: {}",
            diags[0].message
        );
        let span = diags[0]
            .primary_span
            .as_ref()
            .expect("the implicit variant's real position must resolve");
        assert_eq!(
            (span.start.line, span.start.column),
            (4, 5),
            "the position must be `ج`'s own name (line 4, column 5)"
        );
    }

    #[test]
    fn enum_discriminant_positions_do_not_change_the_verdict_set() {
        let codes = |a: &SemanticAnalyzer| -> Vec<String> {
            let mut v: Vec<String> = a
                .diagnostics()
                .diagnostics()
                .iter()
                .filter(|d| d.severity == crate::diagnostic::Severity::Error)
                .map(|d| format!("{:?}", d.code))
                .collect();
            v.sort();
            v
        };
        for source in [
            ENUM_DUPLICATE_DISCRIMINANT,
            ENUM_IMPLICIT_CONFLICT,
            ENUM_EXPLICIT_AFTER_IMPLICIT,
        ] {
            let with = analyze_source_with_span_source(source);
            let without = analyze_source_for_async_gate(source);
            assert_eq!(
                codes(&with),
                codes(&without),
                "span resolution must not change the verdict set for:\n{source}"
            );
        }
    }

    fn raw_pointer_deref_statement() -> Box<dyn Statement> {
        let pointer = Box::new(Identifier {
            token: Token::Identifier("p".into()),
            value: "p".into(),
            span: SourceSpan::default(),
        });
        Box::new(ExpressionStatement {
            token: Token::Asterisk,
            expression: Some(Box::new(PrefixExpression {
                token: Token::Asterisk,
                operator: "*".into(),
                right: pointer,
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    fn external_call_statement() -> Box<dyn Statement> {
        Box::new(ExpressionStatement {
            token: Token::LParen,
            expression: Some(Box::new(CallExpression {
                token: Token::LParen,
                function: Box::new(Identifier {
                    token: Token::Identifier("foreign".into()),
                    value: "foreign".into(),
                    span: SourceSpan::default(),
                }),
                arguments: Vec::new(),
                generic_args: Vec::new(),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    fn raw_pointer_store_statement() -> Box<dyn Statement> {
        let pointer = Box::new(Identifier {
            token: Token::Identifier("p".into()),
            value: "p".into(),
            span: SourceSpan::default(),
        });
        Box::new(ExpressionStatement {
            token: Token::Assign,
            expression: Some(Box::new(InfixExpression {
                token: Token::Assign,
                left: Box::new(PrefixExpression {
                    token: Token::Asterisk,
                    operator: "*".into(),
                    right: pointer,
                    span: SourceSpan::default(),
                }),
                operator: "=".into(),
                right: Box::new(IntegerLiteral {
                    token: Token::Number(5),
                    value: 5,
                    span: SourceSpan::default(),
                }),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    #[test]
    fn raw_pointer_dereference_requires_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();

        analyzer.analyze_statement(raw_pointer_deref_statement().as_ref());

        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("requires an explicit unsafe block")
            }));
    }

    #[test]
    fn raw_pointer_dereference_is_allowed_inside_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();
        let block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![raw_pointer_deref_statement()],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&block);

        assert!(!analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("requires an explicit unsafe block")
            }));
        assert_eq!(analyzer.unsafe_depth, 0, "unsafe scope must be restored");
    }

    /// §3.6: a raw pointer store (`*p = v`) derefs `p`, so it needs `غير_آمن`
    /// just like a read. The assignment branch never analyzed its left operand,
    /// so the store used to pass in safe code and lowered to a raw `store`.
    #[test]
    fn raw_pointer_store_requires_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();

        analyzer.analyze_statement(raw_pointer_store_statement().as_ref());

        assert!(
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("requires an explicit unsafe block")),
            "a raw-pointer store must be rejected outside `غير_آمن`"
        );
    }

    #[test]
    fn raw_pointer_store_is_allowed_inside_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();
        let block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![raw_pointer_store_statement()],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&block);

        assert!(
            !analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("requires an explicit unsafe block")),
            "a raw-pointer store is legal inside `غير_آمن`"
        );
        assert_eq!(analyzer.unsafe_depth, 0, "unsafe scope must be restored");
    }

    /// A projected store must type-check its place like a read. `p.field = v`
    /// with `p: مؤشر` used to pass because the assignment branch never analyzed
    /// the left operand, and lowering emitted a `store` through the pointer.
    #[test]
    fn pointer_field_store_is_rejected_like_a_read() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();

        let store = ExpressionStatement {
            token: Token::Assign,
            expression: Some(Box::new(InfixExpression {
                token: Token::Assign,
                left: Box::new(FieldAccess {
                    token: Token::Dot,
                    object: Box::new(Identifier {
                        token: Token::Identifier("p".into()),
                        value: "p".into(),
                        span: SourceSpan::default(),
                    }),
                    field: Identifier {
                        token: Token::Identifier("س".into()),
                        value: "س".into(),
                        span: SourceSpan::default(),
                    },
                    span: SourceSpan::default(),
                }),
                operator: "=".into(),
                right: Box::new(IntegerLiteral {
                    token: Token::Number(5),
                    value: 5,
                    span: SourceSpan::default(),
                }),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        };

        analyzer.analyze_statement(&store);

        assert!(
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.message.contains("لا يمكن الوصول لحقل")),
            "a field store on a raw pointer must be rejected; diagnostics = {:?}",
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .map(|diagnostic| diagnostic.message.clone())
                .collect::<Vec<_>>()
        );
    }

    /// §3.6: a typed raw pointer names its pointee. `مؤشر<نقطه>` must reach
    /// `p.س` as `(*p).س` (needs `غير_آمن`), not be rejected as an unknown type.
    fn typed_pointer_struct() -> ShahinType {
        ShahinType::Pointer(Box::new(ShahinType::Struct(
            "نقطه".into(),
            vec![("س".into(), ShahinType::Number)],
        )))
    }

    fn typed_pointer_field_access() -> FieldAccess {
        FieldAccess {
            token: Token::Dot,
            object: Box::new(Identifier {
                token: Token::Identifier("p".into()),
                value: "p".into(),
                span: SourceSpan::default(),
            }),
            field: Identifier {
                token: Token::Identifier("س".into()),
                value: "س".into(),
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        }
    }

    fn typed_pointer_field_store_statement() -> Box<dyn Statement> {
        Box::new(ExpressionStatement {
            token: Token::Assign,
            expression: Some(Box::new(InfixExpression {
                token: Token::Assign,
                left: Box::new(typed_pointer_field_access()),
                operator: "=".into(),
                right: Box::new(IntegerLiteral {
                    token: Token::Number(5),
                    value: 5,
                    span: SourceSpan::default(),
                }),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    #[test]
    fn typed_pointer_annotation_parses_pointee() {
        let analyzer = SemanticAnalyzer::new();
        assert_eq!(
            analyzer.string_to_type("مؤشر<عدد>"),
            ShahinType::Pointer(Box::new(ShahinType::Number))
        );
    }

    #[test]
    fn typed_pointer_field_access_reads_pointee_in_unsafe_only() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define("p".into(), typed_pointer_struct())
            .unwrap();

        assert!(matches!(
            analyzer.analyze_expression(&typed_pointer_field_access()),
            ShahinType::Number
        ));
        assert!(
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("requires an explicit unsafe block")),
            "field access through a raw pointer must require `غير_آمن`"
        );
    }

    #[test]
    fn typed_pointer_field_store_is_allowed_inside_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define("p".into(), typed_pointer_struct())
            .unwrap();
        let block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![typed_pointer_field_store_statement()],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&block);

        assert!(
            !analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("requires an explicit unsafe block")),
            "a typed pointer field store is legal inside `غير_آمن`"
        );
        assert_eq!(analyzer.unsafe_depth, 0, "unsafe scope must be restored");
    }

    fn extern_statement(name: &str, params: &[(&str, &str)], ret: Option<&str>) -> ExternStatement {
        let ident = |text: &str| Identifier {
            token: Token::Identifier(text.into()),
            value: text.into(),
            span: SourceSpan::default(),
        };
        ExternStatement {
            token: Token::Extern,
            name: ident(name),
            parameters: params.iter().map(|(p, _)| ident(p)).collect(),
            parameter_types: params.iter().map(|(_, t)| ident(t)).collect(),
            return_type: ret.map(ident),
            c_symbol: None,
            is_inline: false,
            span: SourceSpan::default(),
        }
    }

    fn extern_abi_mismatches(analyzer: &SemanticAnalyzer) -> Vec<String> {
        analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.code == error_codes::OWN_FFI_ABI_MISMATCH)
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    }

    /// The registry is the authority for the raw-pointer boundary. Declaring
    /// the allocator's `i8*` result as `عدد` retypes pointer bits as an
    /// integer, so it must be rejected (spec/04_ownership.md §3.6, INV-FFI-12).
    #[test]
    fn extern_abi_pointer_return_lie_is_rejected() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze_extern_statement(&extern_statement(
            "ذاكرة_احصل",
            &[("حجم", "عدد")],
            Some("عدد"),
        ));

        let mismatches = extern_abi_mismatches(&analyzer);
        assert_eq!(mismatches.len(), 1, "mismatches = {:?}", mismatches);
        assert!(
            mismatches[0].contains("'i8*'"),
            "message must name the expected pointer type: {}",
            mismatches[0]
        );
    }

    #[test]
    fn extern_abi_matching_memory_signature_is_accepted() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze_extern_statement(&extern_statement(
            "ذاكرة_احصل",
            &[("حجم", "عدد")],
            Some("مؤشر"),
        ));
        analyzer.analyze_extern_statement(&extern_statement(
            "ذاكرة_قارن",
            &[("أ", "مؤشر"), ("ب", "مؤشر"), ("حجم", "عدد")],
            Some("منطقي"),
        ));

        assert!(
            extern_abi_mismatches(&analyzer).is_empty(),
            "the shipped memory module signatures must satisfy the registry"
        );
    }

    #[test]
    fn extern_abi_arity_mismatch_is_rejected() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze_extern_statement(&extern_statement("ذاكرة_أرجع", &[], None));

        let mismatches = extern_abi_mismatches(&analyzer);
        assert_eq!(mismatches.len(), 1, "mismatches = {:?}", mismatches);
        assert!(mismatches[0].contains("عدد المعاملات"));
    }

    #[test]
    fn extern_abi_pointer_param_lie_is_rejected() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze_extern_statement(&extern_statement(
            "ذاكرة_أرجع",
            &[("مؤشر", "عدد")],
            None,
        ));

        let mismatches = extern_abi_mismatches(&analyzer);
        assert_eq!(mismatches.len(), 1, "mismatches = {:?}", mismatches);
        assert!(mismatches[0].contains("'i64'"));
    }

    /// Legacy array entry points store unboxed scalar bits in `void*` slots,
    /// so their integer-typed source declarations are intentional and must not
    /// be judged against the registry's slot type.
    #[test]
    fn extern_abi_legacy_array_slots_are_not_checked() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze_extern_statement(&extern_statement(
            "مصفوفة_عين",
            &[("م", "مصفوفة"), ("مؤشر", "عدد"), ("قيمة", "عدد")],
            None,
        ));

        assert!(
            extern_abi_mismatches(&analyzer).is_empty(),
            "array bit-slot declarations are outside the raw-pointer boundary"
        );
    }

    /// §3.6: a raw pointer parameter is Copy. An extern declared
    /// `(مؤشر: مؤشر)` must not publish a Move contract for a bitwise-copyable
    /// handle.
    #[test]
    fn raw_pointer_parameter_ownership_is_copy() {
        assert_eq!(
            SemanticAnalyzer::derive_param_ownership_from_str("مؤشر"),
            ParamOwnership::Copy
        );
        assert_eq!(
            SemanticAnalyzer::derive_param_ownership_from_str("Pointer"),
            ParamOwnership::Copy
        );
    }

    #[test]
    fn external_call_requires_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "foreign".into(),
                ShahinType::Function(Vec::new(), Box::new(ShahinType::Number)),
            )
            .unwrap();
        analyzer.extern_functions.insert("foreign".into());

        analyzer.analyze_statement(external_call_statement().as_ref());

        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("Calling external function 'foreign'")
            }));
    }

    #[test]
    fn external_call_is_allowed_inside_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "foreign".into(),
                ShahinType::Function(Vec::new(), Box::new(ShahinType::Number)),
            )
            .unwrap();
        analyzer.extern_functions.insert("foreign".into());
        let block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![external_call_statement()],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&block);

        assert!(!analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("Calling external function 'foreign'")
            }));
        assert_eq!(analyzer.unsafe_depth, 0, "unsafe scope must be restored");
    }

    #[test]
    fn nested_function_does_not_inherit_enclosing_unsafe_block() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "p".into(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            )
            .unwrap();
        let function = FunctionStatement {
            token: Token::Function,
            name: Identifier {
                token: Token::Identifier("later".into()),
                value: "later".into(),
                span: SourceSpan::default(),
            },
            parameters: Vec::new(),
            return_type: None,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![raw_pointer_deref_statement()],
                span: SourceSpan::default(),
            },
            type_params: Vec::new(),
            where_clause: None,
            is_inline: false,
            is_public: false,
            is_async: false,
            span: SourceSpan::default(),
        };
        let unsafe_block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![Box::new(function)],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&unsafe_block);

        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("requires an explicit unsafe block")
            }));
        assert_eq!(analyzer.unsafe_depth, 0, "unsafe scope must be restored");
    }

    fn extern_alias_statement() -> Box<dyn Statement> {
        Box::new(VarStatement {
            token: Token::Let,
            name: Identifier {
                token: Token::Identifier("alias".into()),
                value: "alias".into(),
                span: SourceSpan::default(),
            },
            var_type: None,
            value: Some(Box::new(Identifier {
                token: Token::Identifier("foreign".into()),
                value: "foreign".into(),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    fn indirect_external_call_statement() -> Box<dyn Statement> {
        Box::new(ExpressionStatement {
            token: Token::LParen,
            expression: Some(Box::new(CallExpression {
                token: Token::LParen,
                function: Box::new(Identifier {
                    token: Token::Identifier("alias".into()),
                    value: "alias".into(),
                    span: SourceSpan::default(),
                }),
                arguments: Vec::new(),
                generic_args: Vec::new(),
                span: SourceSpan::default(),
            })),
            span: SourceSpan::default(),
        })
    }

    fn analyzer_with_extern_function() -> SemanticAnalyzer {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "foreign".into(),
                ShahinType::UnsafeFunction(Vec::new(), Box::new(ShahinType::Number)),
            )
            .unwrap();
        analyzer.extern_functions.insert("foreign".into());
        analyzer
    }

    #[test]
    fn indirect_external_call_requires_unsafe_after_local_alias() {
        let mut analyzer = analyzer_with_extern_function();
        analyzer.analyze_statement(extern_alias_statement().as_ref());
        assert!(matches!(
            analyzer.current_scope().get("alias"),
            Some(ShahinType::UnsafeFunction(_, _))
        ));
        analyzer.analyze_statement(indirect_external_call_statement().as_ref());

        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("Calling external function value 'alias'")
            }));
    }

    #[test]
    fn indirect_external_call_is_allowed_inside_unsafe_after_local_alias() {
        let mut analyzer = analyzer_with_extern_function();
        let block = UnsafeBlockStatement {
            token: Token::Unsafe,
            body: BlockStatement {
                token: Token::LBrace,
                statements: vec![extern_alias_statement(), indirect_external_call_statement()],
                span: SourceSpan::default(),
            },
            span: SourceSpan::default(),
        };

        analyzer.analyze_unsafe_block(&block);

        assert!(!analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| {
                diagnostic
                    .message
                    .contains("Calling external function value 'alias'")
            }));
    }

    #[test]
    fn unsafe_and_safe_function_types_do_not_unify() {
        let mut analyzer = SemanticAnalyzer::new();
        let safe = ShahinType::Function(Vec::new(), Box::new(ShahinType::Number));
        let unsafe_fn = ShahinType::UnsafeFunction(Vec::new(), Box::new(ShahinType::Number));

        assert!(!analyzer.unify(safe, unsafe_fn, None));
    }

    #[test]
    fn non_owning_reference_cannot_be_cast_to_unique_pointer() {
        let mut analyzer = SemanticAnalyzer::new();
        analyzer
            .current_scope()
            .define(
                "borrow".into(),
                ShahinType::Ref(Box::new(ShahinType::Number), false),
            )
            .unwrap();
        let cast = CastExpression {
            token: Token::AsUnsafe,
            expression: Box::new(Identifier {
                token: Token::Identifier("borrow".into()),
                value: "borrow".into(),
                span: SourceSpan::default(),
            }),
            target_type: Identifier {
                token: Token::Identifier("مؤشر".into()),
                value: "مؤشر".into(),
                span: SourceSpan::default(),
            },
            is_unsafe: true,
            span: SourceSpan::default(),
        };

        let result = analyzer.analyze_expression(&cast);
        assert!(matches!(result, ShahinType::Pointer(_)));
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.message.contains("non-owning reference")));
    }

    #[test]
    fn unknown_callback_parameter_is_inferred_safe_and_rejects_extern_type() {
        let mut analyzer = SemanticAnalyzer::new();
        let callback_type = analyzer.new_type_var();
        analyzer
            .current_scope()
            .define("callback".into(), callback_type.clone())
            .unwrap();
        let call = CallExpression {
            token: Token::LParen,
            function: Box::new(Identifier {
                token: Token::Identifier("callback".into()),
                value: "callback".into(),
                span: SourceSpan::default(),
            }),
            arguments: Vec::new(),
            generic_args: Vec::new(),
            span: SourceSpan::default(),
        };

        analyzer.analyze_call_expression(&call);

        assert!(matches!(
            analyzer.resolve_type(callback_type.clone()),
            ShahinType::Function(_, _)
        ));
        assert!(!analyzer.unify(
            callback_type,
            ShahinType::UnsafeFunction(Vec::new(), Box::new(ShahinType::Void)),
            None,
        ));
    }

    #[test]
    fn test_scope_define_and_get() {
        let mut scope = Scope::new();
        let result = scope.define("x".to_string(), ShahinType::Number);
        assert!(result.is_ok());

        assert_eq!(scope.get("x"), Some(ShahinType::Number));
    }

    #[test]
    fn test_scope_child_inheritance() {
        let mut parent = Scope::new();
        let result = parent.define("x".to_string(), ShahinType::Number);
        assert!(result.is_ok());

        let child = Scope::new_child(Box::new(parent));

        assert_eq!(child.get("x"), Some(ShahinType::Number));
    }

    #[test]
    fn test_type_display() {
        assert_eq!(format!("{}", ShahinType::Number), "عدد");
        assert_eq!(format!("{}", ShahinType::Float), "عدد عشري");
        assert_eq!(format!("{}", ShahinType::Boolean), "منطقي");
    }

    #[test]
    fn test_function_type_display() {
        let func_type = ShahinType::Function(
            vec![ShahinType::Number, ShahinType::Number],
            Box::new(ShahinType::Number),
        );
        assert_eq!(format!("{}", func_type), "دالة(عدد, عدد) -> عدد");
    }

    #[test]
    fn test_match_exhaustiveness_bool() {
        use crate::ast::{BooleanLiteral, IntegerLiteral, MatchArm, MatchExpression};
        let mut analyzer = SemanticAnalyzer::new();

        let match_expr = MatchExpression {
            span: SourceSpan::default(),
            token: Token::Match,
            expression: Box::new(BooleanLiteral {
                span: SourceSpan::default(),
                token: Token::True,
                value: true,
            }),
            arms: vec![MatchArm {
                span: SourceSpan::default(),
                pattern: Pattern::BoolLiteral(true),
                consequence: Box::new(IntegerLiteral {
                    span: SourceSpan::default(),
                    token: Token::Number(1),
                    value: 1,
                }),
            }],
        };

        analyzer.analyze_match_expression(&match_expr);
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|e| e.message.contains("يفتقد: خطأ")));
    }

    #[test]
    fn test_match_unreachable_pattern() {
        use crate::ast::{BooleanLiteral, IntegerLiteral, MatchArm, MatchExpression};
        let mut analyzer = SemanticAnalyzer::new();

        let match_expr = MatchExpression {
            span: SourceSpan::default(),
            token: Token::Match,
            expression: Box::new(BooleanLiteral {
                span: SourceSpan::default(),
                token: Token::True,
                value: true,
            }),
            arms: vec![
                MatchArm {
                    span: SourceSpan::default(),
                    pattern: Pattern::Wildcard,
                    consequence: Box::new(IntegerLiteral {
                        span: SourceSpan::default(),
                        token: Token::Number(1),
                        value: 1,
                    }),
                },
                MatchArm {
                    span: SourceSpan::default(),
                    pattern: Pattern::BoolLiteral(true),
                    consequence: Box::new(IntegerLiteral {
                        span: SourceSpan::default(),
                        token: Token::Number(2),
                        value: 2,
                    }),
                },
            ],
        };

        analyzer.analyze_match_expression(&match_expr);
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|e| e.message.contains("غير قابل للوصول")));
    }

    #[test]
    fn test_bounded_polymorphism() {
        use crate::ast::{
            BlockStatement, ExpressionStatement, FunctionParameter, FunctionStatement, Identifier,
            ImplTraitStatement, MethodCall, StructField, StructStatement, TraitMethod,
            TraitStatement, TypeParameter,
        };
        let mut analyzer = SemanticAnalyzer::new();

        let ident_printable = Identifier {
            token: Token::Identifier("قابل_للطباعة".to_string()),
            value: "قابل_للطباعة".to_string(),
            span: SourceSpan::default(),
        };
        let ident_print = Identifier {
            token: Token::Identifier("اطبع".to_string()),
            value: "اطبع".to_string(),
            span: SourceSpan::default(),
        };
        let ident_point = Identifier {
            token: Token::Identifier("نقطة".to_string()),
            value: "نقطة".to_string(),
            span: SourceSpan::default(),
        };
        let ident_x = Identifier {
            token: Token::Identifier("س".to_string()),
            value: "س".to_string(),
            span: SourceSpan::default(),
        };
        let ident_t = Identifier {
            token: Token::Identifier("ت".to_string()),
            value: "ت".to_string(),
            span: SourceSpan::default(),
        };
        let ident_show = Identifier {
            token: Token::Identifier("عرض".to_string()),
            value: "عرض".to_string(),
            span: SourceSpan::default(),
        };

        // 1. Define Trait: صفة قابل_للطباعة { دالة اطبع() }
        let trait_stmt = TraitStatement {
            span: SourceSpan::default(),
            token: Token::Trait,
            name: ident_printable.clone(),
            methods: vec![TraitMethod {
                span: SourceSpan::default(),
                name: ident_print.clone(),
                parameters: vec![],
                return_type: None,
                is_async: false,
                has_default_impl: false,
                default_body: None,
            }],
            associated_types: vec![],
            is_public: true,
            bounds: vec![],
            where_clause: None,
            nested_traits: vec![],
        };
        analyzer.analyze_trait_statement(&trait_stmt);

        // 2. Define Struct: هيكل نقطة { س: عدد }
        let struct_stmt = StructStatement {
            span: SourceSpan::default(),
            token: Token::Struct,
            name: ident_point.clone(),
            fields: vec![StructField {
                span: SourceSpan::default(),
                name: ident_x.clone(),
                field_type: Identifier {
                    token: Token::Identifier("عدد".to_string()),
                    value: "عدد".to_string(),
                    span: SourceSpan::default(),
                },
            }],
            methods: vec![],
            type_params: vec![],
            is_public: true,
            where_clause: None,
        };
        analyzer.analyze_struct_statement(&struct_stmt);

        // 3. Implement Trait for Struct: تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() {} }
        let impl_stmt = ImplTraitStatement {
            span: SourceSpan::default(),
            token: Token::ImplTrait,
            trait_name: ident_printable.clone(),
            struct_name: ident_point.clone(),
            type_params: vec![],
            target_pattern: "نقطة".to_string(),
            methods: vec![Box::new(FunctionStatement {
                span: SourceSpan::default(),
                token: Token::Function,
                name: ident_print.clone(),
                parameters: vec![],
                return_type: None,
                body: BlockStatement {
                    span: SourceSpan::default(),
                    token: Token::LBrace,
                    statements: vec![],
                },
                is_inline: false,
                is_public: true,
                is_async: false,
                type_params: vec![],
                where_clause: None,
            })],
        };
        analyzer.analyze_impl_trait_statement(&impl_stmt);

        // 4. Define Generic function with bound: دالة عرض<ت: قابل_للطباعة>(س: ت) { س.اطبع() }
        let gen_func = FunctionStatement {
            span: SourceSpan::default(),
            token: Token::Function,
            name: ident_show.clone(),
            type_params: vec![TypeParameter {
                name: ident_t.clone(),
                bounds: vec![ident_printable.clone()],
                kind: crate::ast::TypeParameterKind::Type,
            }],
            parameters: vec![FunctionParameter {
                span: SourceSpan::default(),
                name: ident_x.clone(),
                param_type: Some(ident_t.clone()),
            }],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Dot,
                    expression: Some(Box::new(MethodCall {
                        span: SourceSpan::default(),
                        token: Token::Dot,
                        object: Box::new(ident_x.clone()),
                        method: ident_print.clone(),
                        arguments: vec![],
                    })),
                })],
            },
            is_inline: false,
            is_public: true,
            is_async: false,
            where_clause: None,
        };

        analyzer.analyze_function_statement(&gen_func);

        // Assert no errors
        assert!(
            analyzer.diagnostics().has_errors() == false,
            "Errors found: {:?}",
            analyzer.diagnostics().diagnostics()
        );
    }

    #[test]
    fn test_closure_capture_detection() {
        use crate::ast::{
            BlockStatement, ExpressionStatement, Identifier, InfixExpression, IntegerLiteral,
            VarStatement,
        };

        let mut analyzer = SemanticAnalyzer::new();

        // إنشاء متغير خارجي: متغير س = 5
        let outer_var = VarStatement {
            span: SourceSpan::default(),
            token: Token::Var,
            name: Identifier {
                token: Token::Identifier("س".to_string()),
                value: "س".to_string(),
                span: SourceSpan::default(),
            },
            var_type: None,
            value: Some(Box::new(IntegerLiteral {
                span: SourceSpan::default(),
                token: Token::Number(5),
                value: 5,
            })),
        };
        analyzer.analyze_var_statement(&outer_var);

        // إنشاء closure يستخدم المتغير الخارجي: || س + 1
        let closure_expr = ClosureLiteral {
            span: SourceSpan::default(),
            token: Token::Pipe,
            parameters: vec![],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Plus,
                    expression: Some(Box::new(InfixExpression {
                        span: SourceSpan::default(),
                        token: Token::Plus,
                        left: Box::new(Identifier {
                            token: Token::Identifier("س".to_string()),
                            value: "س".to_string(),
                            span: SourceSpan::default(),
                        }),
                        operator: "+".to_string(),
                        right: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(1),
                            value: 1,
                        }),
                    })),
                })],
            },
            is_move: false,
            captures: std::cell::RefCell::new(Vec::new()),
        };

        // تحليل closure
        let _result_type = analyzer.analyze_closure_literal(&closure_expr);

        // التأكد من أنه تم التقاط المتغير 'س'
        let captures = closure_expr.captures.borrow();
        assert_eq!(captures.len(), 1, "يجب التقاط متغير خارجي واحد");
        assert_eq!(captures[0].name, "س", "يجب التقاط المتغير 'س'");
        assert_eq!(captures[0].mode, CaptureMode::Borrow, "قراءة فقط ← Borrow");

    }

    #[test]
    fn test_closure_no_capture_when_no_outer_var() {
        // إنشاء closure بدون استخدام متغيرات خارجية: || 5 + 3
        let closure_expr = ClosureLiteral {
            span: SourceSpan::default(),
            token: Token::Pipe,
            parameters: vec![],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Plus,
                    expression: Some(Box::new(InfixExpression {
                        span: SourceSpan::default(),
                        token: Token::Plus,
                        left: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(5),
                            value: 5,
                        }),
                        operator: "+".to_string(),
                        right: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(3),
                            value: 3,
                        }),
                    })),
                })],
            },
            is_move: false,
            captures: std::cell::RefCell::new(Vec::new()),
        };

        let mut analyzer = SemanticAnalyzer::new();
        let _result_type = analyzer.analyze_closure_literal(&closure_expr);

        // التأكد من عدم وجود أي متغيرات ملتقطة
        let captures = closure_expr.captures.borrow();
        assert_eq!(captures.len(), 0, "لا يجب التقاط أي متغيرات");
    }

    #[test]
    fn test_closure_capture_mut_borrow() {
        use crate::ast::{
            BlockStatement, ExpressionStatement, Identifier, InfixExpression, IntegerLiteral,
            VarStatement,
        };

        let mut analyzer = SemanticAnalyzer::new();

        // إنشاء متغير خارجي: متغير س = 5
        let outer_var = VarStatement {
            span: SourceSpan::default(),
            token: Token::Var,
            name: Identifier {
                token: Token::Identifier("س".to_string()),
                value: "س".to_string(),
                span: SourceSpan::default(),
            },
            var_type: None,
            value: Some(Box::new(IntegerLiteral {
                span: SourceSpan::default(),
                token: Token::Number(5),
                value: 5,
            })),
        };
        analyzer.analyze_var_statement(&outer_var);

        // إنشاء closure يعدل المتغير الخارجي: || { س = 10 }
        let closure_expr = ClosureLiteral {
            span: SourceSpan::default(),
            token: Token::Pipe,
            parameters: vec![],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Assign,
                    expression: Some(Box::new(InfixExpression {
                        span: SourceSpan::default(),
                        token: Token::Assign,
                        left: Box::new(Identifier {
                            token: Token::Identifier("س".to_string()),
                            value: "س".to_string(),
                            span: SourceSpan::default(),
                        }),
                        operator: "=".to_string(),
                        right: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(10),
                            value: 10,
                        }),
                    })),
                })],
            },
            is_move: false,
            captures: std::cell::RefCell::new(Vec::new()),
        };

        let _result_type = analyzer.analyze_closure_literal(&closure_expr);

        // التأكد من أنه تم التقاط المتغير 'س' كـ MutBorrow
        let captures = closure_expr.captures.borrow();
        assert_eq!(captures.len(), 1, "يجب التقاط متغير خارجي واحد");
        assert_eq!(captures[0].name, "س", "يجب التقاط المتغير 'س'");
        assert_eq!(
            captures[0].mode,
            CaptureMode::MutBorrow,
            "كتابة ← MutBorrow"
        );
    }

    #[test]
    fn test_closure_capture_move() {
        use crate::ast::{
            BlockStatement, ExpressionStatement, Identifier, InfixExpression, IntegerLiteral,
            VarStatement,
        };

        let mut analyzer = SemanticAnalyzer::new();

        // إنشاء متغير خارجي: متغير س = 5
        let outer_var = VarStatement {
            span: SourceSpan::default(),
            token: Token::Var,
            name: Identifier {
                token: Token::Identifier("س".to_string()),
                value: "س".to_string(),
                span: SourceSpan::default(),
            },
            var_type: None,
            value: Some(Box::new(IntegerLiteral {
                span: SourceSpan::default(),
                token: Token::Number(5),
                value: 5,
            })),
        };
        analyzer.analyze_var_statement(&outer_var);

        // إنشاء move closure: move || س + 1
        let closure_expr = ClosureLiteral {
            span: SourceSpan::default(),
            token: Token::Move,
            parameters: vec![],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Plus,
                    expression: Some(Box::new(InfixExpression {
                        span: SourceSpan::default(),
                        token: Token::Plus,
                        left: Box::new(Identifier {
                            token: Token::Identifier("س".to_string()),
                            value: "س".to_string(),
                            span: SourceSpan::default(),
                        }),
                        operator: "+".to_string(),
                        right: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(1),
                            value: 1,
                        }),
                    })),
                })],
            },
            is_move: true,
            captures: std::cell::RefCell::new(Vec::new()),
        };

        let _result_type = analyzer.analyze_closure_literal(&closure_expr);

        // التأكد من أنه تم التقاط المتغير 'س' كـ Move
        let captures = closure_expr.captures.borrow();
        assert_eq!(
            captures.len(),
            1,
            "يجب التقاط متغير خارجي واحد في move closure"
        );
        assert_eq!(captures[0].name, "س", "يجب التقاط المتغير 'س'");
        assert_eq!(captures[0].mode, CaptureMode::Move, "move closure ← Move");
    }

    #[test]
    fn test_closure_capture_end_to_end_mir() {
        use crate::ast::{
            BlockStatement, ExpressionStatement, Identifier, InfixExpression, IntegerLiteral,
            VarStatement,
        };

        let mut analyzer = SemanticAnalyzer::new();

        // إنشاء متغير خارجي
        let outer_var = VarStatement {
            span: SourceSpan::default(),
            token: Token::Var,
            name: Identifier {
                token: Token::Identifier("س".to_string()),
                value: "س".to_string(),
                span: SourceSpan::default(),
            },
            var_type: None,
            value: Some(Box::new(IntegerLiteral {
                span: SourceSpan::default(),
                token: Token::Number(5),
                value: 5,
            })),
        };
        analyzer.analyze_var_statement(&outer_var);

        // إنشاء closure: || س + 1
        let closure_expr = ClosureLiteral {
            span: SourceSpan::default(),
            token: Token::Pipe,
            parameters: vec![],
            return_type: None,
            body: BlockStatement {
                span: SourceSpan::default(),
                token: Token::LBrace,
                statements: vec![Box::new(ExpressionStatement {
                    span: SourceSpan::default(),
                    token: Token::Plus,
                    expression: Some(Box::new(InfixExpression {
                        span: SourceSpan::default(),
                        token: Token::Plus,
                        left: Box::new(Identifier {
                            token: Token::Identifier("س".to_string()),
                            value: "س".to_string(),
                            span: SourceSpan::default(),
                        }),
                        operator: "+".to_string(),
                        right: Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: Token::Number(1),
                            value: 1,
                        }),
                    })),
                })],
            },
            is_move: false,
            captures: std::cell::RefCell::new(Vec::new()),
        };

        // تشغيل التحليل الدلالي على closure
        analyzer.analyze_closure_literal(&closure_expr);

        // التحقق من الالتقاط
        let captures = closure_expr.captures.borrow();
        assert_eq!(captures.len(), 1, "يجب التقاط متغير خارجي واحد");
        assert_eq!(captures[0].name, "س", "يجب التقاط المتغير 'س'");
        assert_eq!(captures[0].mode, CaptureMode::Borrow, "قراءة فقط ← Borrow");

    }

    #[test]
    fn legacy_pipeline_rejects_await_with_canonical_code() {
        let analyzer = analyze_source_for_async_gate("انتظر جلب_بيانات()");
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|d| { d.code == error_codes::SEM_UNSUPPORTED_ASYNC }));
    }

    #[test]
    fn legacy_pipeline_rejects_async_function_with_canonical_code() {
        let analyzer = analyze_source_for_async_gate("تزامني دالة جلب_بيانات() { }");
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|d| { d.code == error_codes::SEM_UNSUPPORTED_ASYNC }));
    }

    #[test]
    fn legacy_pipeline_rejects_async_trait_method_with_canonical_code() {
        let source = "عام تزامني صفة شبكة { تزامني دالة جلب() كـ نص }";
        let analyzer = analyze_source_for_async_gate(source);
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|d| { d.code == error_codes::SEM_UNSUPPORTED_ASYNC }));
    }

    #[test]
    fn legacy_pipeline_rejects_async_struct_method_with_canonical_code() {
        let analyzer = analyze_source_for_async_gate("هيكل بيانات { تزامني دالة جلب(ذات) { } }");
        assert!(analyzer
            .diagnostics()
            .diagnostics()
            .iter()
            .any(|d| { d.code == error_codes::SEM_UNSUPPORTED_ASYNC }));
    }

    // AO-LEGACY-READ-CHECK-NULL-SPAN-01 (measured 2026-11-09): the #104 read
    // check must not decide liveness it cannot order. Without a span source the
    // dummy (0,0) positions make every holdered borrow look live, so a legal
    // borrow-then-read was refused in every null-resolver harness. With real
    // positions the same program is accepted (CLI, measured), the filed #104
    // witness is still refused, and a read after the holder's last use stays
    // legal — the three halves of the rule.
    const LEGAL_BORROW_THEN_READ: &str = "هيكل نقطه { قيمه: عدد }\n\
دالة main() -> عدد {\n\
    متغير ج = نقطه { قيمه: 4 }\n\
    متغير ر = &متحرك ج\n\
    ر.قيمه = 9\n\
    اطبع(ج.قيمه)\n\
    رجع 0\n\
}";
    const LIVE_BORROW_READ: &str = "هيكل نقطه { قيمه: عدد }\n\
دالة main() -> عدد {\n\
    متغير ج = نقطه { قيمه: 4 }\n\
    متغير ر = &متحرك ج\n\
    اطبع(ج.قيمه)\n\
    رجع 0\n\
}";

    fn has_read_while_borrowed(analyzer: &SemanticAnalyzer) -> bool {
        analyzer.diagnostics().diagnostics().iter().any(|d| {
            d.code == error_codes::OWN_CANNOT_BORROW && d.message.contains("لا يمكن قراءة المتغير")
        })
    }

    #[test]
    fn null_resolver_read_check_does_not_invent_liveness() {
        // No `SourceManager`: every position is (0,0), so the check must stay
        // silent instead of refusing the legal P6/T16 reborrow shape.
        let analyzer = analyze_source_for_async_gate(LEGAL_BORROW_THEN_READ);
        assert!(
            !has_read_while_borrowed(&analyzer),
            "null-resolver mode refused a legal read after the holder's last use: {:?}",
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn real_positions_still_refuse_a_read_under_a_live_unique_borrow() {
        let analyzer = analyze_source_with_span_source(LIVE_BORROW_READ);
        assert!(
            has_read_while_borrowed(&analyzer),
            "the #104 witness must stay refused when positions exist: {:?}",
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn real_positions_accept_a_read_after_the_holder_last_use() {
        let analyzer = analyze_source_with_span_source(LEGAL_BORROW_THEN_READ);
        assert!(
            !has_read_while_borrowed(&analyzer),
            "a read after the holder's last use is legal under NLL: {:?}",
            analyzer
                .diagnostics()
                .diagnostics()
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        );
    }
}

/// Walk a template type and a concrete value type in parallel, recording
/// TypeVar id -> concrete type substitutions.
fn collect_typevar_subst(
    subst: &mut HashMap<usize, ShahinType>,
    template: &ShahinType,
    value: &ShahinType,
) {
    match (template, value) {
        (ShahinType::TypeVar(id), v) => {
            subst.insert(*id, v.clone());
        }
        (ShahinType::Array(t, _), ShahinType::Array(v, _)) => {
            collect_typevar_subst(subst, t, v);
        }
        (ShahinType::Optional(t), ShahinType::Optional(v)) => {
            collect_typevar_subst(subst, t, v);
        }
        (ShahinType::Pointer(t), ShahinType::Pointer(v)) => {
            collect_typevar_subst(subst, t, v);
        }
        (ShahinType::Ref(t, _), ShahinType::Ref(v, _)) => {
            collect_typevar_subst(subst, t, v);
        }
        _ => {}
    }
}
