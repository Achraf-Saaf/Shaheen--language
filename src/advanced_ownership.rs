//! # Advanced Ownership Features — ميزات الملكية المتقدمة
//!
//! يتضمن:
//! - Pattern Matching Ownership (destructuring)
//! - Trait Bounds for Generic Ownership (T: Copy, T: Drop)
//! - Deref Coercion
//! - Higher-Ranked Lifetimes (for<'a>)
//! - Send/Sync Marker Validation

use crate::mir::TypeId;
use crate::mir::{BorrowKind, LocalId, Operand, Place, Rvalue};
use crate::ownership::{OwnershipError, OwnershipSystem};
use std::collections::{HashMap, HashSet};

// ============================================================================
// 1. Pattern Matching Ownership — ملكية أنماط التطابق
// ============================================================================

/// نمط تطابق — يمثل كيف يتم تفكيك القيمة
#[derive(Debug, Clone)]
pub enum Pattern {
    /// متغير: `x` — ينقل أو ينسخ
    Variable { name: String, local_id: LocalId },
    /// تجاهل: `_`
    Wildcard,
    /// هيكل: `Point { x, y }`
    Struct {
        struct_name: String,
        fields: Vec<(String, Pattern)>,
    },
    /// تعداد: `Some(x)` أو `None`
    Enum {
        enum_name: String,
        variant: String,
        fields: Vec<Pattern>,
    },
    /// مصفوفة: `[a, b, rest @ ..]`
    Slice {
        prefix: Vec<Pattern>,
        rest: Option<Box<Pattern>>,
        suffix: Vec<Pattern>,
    },
    /// مرجع: `&x`
    Reference {
        pattern: Box<Pattern>,
        mutable: bool,
    },
    /// ثابت: `5` أو `"hello"`
    Constant,
    /// نمط ب⚤: `x @ pattern`
    Binding {
        name: String,
        local_id: LocalId,
        pattern: Box<Pattern>,
    },
}

/// تحليل ملكية الأنماط — يتتبع النقل/النسخ عبر التفكيك
pub struct PatternOwnershipAnalyzer {
    /// المتغيرات المنقولة عبر الأنماط
    moved_vars: Vec<LocalId>,
    /// المتغيرات المنسوخة عبر الأنماط
    copied_vars: Vec<LocalId>,
    /// المتغيرات المقترضة عبر الأنماط
    borrowed_vars: Vec<(LocalId, BorrowKind)>,
}

impl PatternOwnershipAnalyzer {
    pub fn new() -> Self {
        Self {
            moved_vars: Vec::new(),
            copied_vars: Vec::new(),
            borrowed_vars: Vec::new(),
        }
    }

    /// تحليل نمط: هل ينقل أم ينسخ القيمة؟
    /// في Rust: `let (a, b) = tuple;` ينقل إذا كان tuple نوع Move
    pub fn analyze_pattern(
        &mut self,
        pattern: &Pattern,
        is_copy_type: bool,
        ownership: &mut OwnershipSystem,
    ) -> Result<Vec<LocalId>, OwnershipError> {
        let mut bound_vars = Vec::new();

        match pattern {
            Pattern::Variable { local_id, .. } => {
                if is_copy_type {
                    self.copied_vars.push(*local_id);
                } else {
                    self.moved_vars.push(*local_id);
                }
                bound_vars.push(*local_id);
            }
            Pattern::Wildcard => {
                // لا يربط متغيراً لكن قد ينقل/ينسخ
            }
            Pattern::Struct { fields, .. } => {
                // تفكيك هيكل: كل حقل يُعالَج
                for (_field_name, field_pattern) in fields {
                    let field_vars =
                        self.analyze_pattern(field_pattern, is_copy_type, ownership)?;
                    bound_vars.extend(field_vars);
                }
            }
            Pattern::Enum { fields, .. } => {
                for field_pattern in fields {
                    let field_vars =
                        self.analyze_pattern(field_pattern, is_copy_type, ownership)?;
                    bound_vars.extend(field_vars);
                }
            }
            Pattern::Slice {
                prefix,
                rest,
                suffix,
            } => {
                for p in prefix {
                    let vars = self.analyze_pattern(p, is_copy_type, ownership)?;
                    bound_vars.extend(vars);
                }
                if let Some(r) = rest {
                    let vars = self.analyze_pattern(r, is_copy_type, ownership)?;
                    bound_vars.extend(vars);
                }
                for s in suffix {
                    let vars = self.analyze_pattern(s, is_copy_type, ownership)?;
                    bound_vars.extend(vars);
                }
            }
            Pattern::Reference { pattern, mutable } => {
                // مرجع: يستعير بدلاً من نقل
                if *mutable {
                    self.borrowed_vars
                        .push((pattern_bound_local(pattern), BorrowKind::Mutable));
                } else {
                    self.borrowed_vars
                        .push((pattern_bound_local(pattern), BorrowKind::Shared));
                }
                let vars = self.analyze_pattern(pattern, true, ownership)?; // References are Copy
                bound_vars.extend(vars);
            }
            Pattern::Constant => {
                // ثابت — لا ملكية
            }
            Pattern::Binding {
                local_id, pattern, ..
            } => {
                // `x @ pattern` — يربط x AND يطابق pattern
                if is_copy_type {
                    self.copied_vars.push(*local_id);
                } else {
                    self.moved_vars.push(*local_id);
                }
                bound_vars.push(*local_id);
                let inner_vars = self.analyze_pattern(pattern, is_copy_type, ownership)?;
                bound_vars.extend(inner_vars);
            }
        }

        Ok(bound_vars)
    }

    /// الحصول على المتغيرات المنقولة
    pub fn moved_vars(&self) -> &[LocalId] {
        &self.moved_vars
    }

    /// الحصول على المتغيرات المنسوخة
    pub fn copied_vars(&self) -> &[LocalId] {
        &self.copied_vars
    }
}

/// استخراج أول local_id من نمط (للمرجع)
fn pattern_bound_local(pattern: &Pattern) -> LocalId {
    match pattern {
        Pattern::Variable { local_id, .. } | Pattern::Binding { local_id, .. } => *local_id,
        Pattern::Reference { pattern, .. } => pattern_bound_local(pattern),
        _ => 0, // fallback
    }
}

// ============================================================================
// 2. Trait Bounds for Generic Ownership — قيود الملكية العامة
// ============================================================================

/// قيد الملكية على نوع عام
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OwnershipBound {
    /// T: Copy — يمكن نسخه (لا يحتاج Drop)
    Copy,
    /// T: Drop — يحتاج إسقاط
    Drop,
    /// T: Clone — يمكن استنساخه
    Clone,
    /// T: Send — يمكن نقله بين الخيوط
    Send,
    /// T: Sync — يمكن مشاركته بين الخيوط
    Sync,
    /// T: 'a — يجب أن يعيش أطول من 'a
    Outlives(String),
    /// T: PartialEq, T: Eq, etc.
    OtherTrait(String),
}

/// فاحص قيود الملكية العامة
pub struct GenericOwnershipChecker {
    /// القيود المعروفة لكل نوع
    type_bounds: HashMap<String, HashSet<OwnershipBound>>,
    /// الأنواع المعروفة كـ Copy
    known_copy_types: HashSet<String>,
    /// الأنواع المعروفة كـ Send
    known_send_types: HashSet<String>,
}

impl GenericOwnershipChecker {
    pub fn new() -> Self {
        let mut checker = Self {
            type_bounds: HashMap::new(),
            known_copy_types: HashSet::new(),
            known_send_types: HashSet::new(),
        };

        // تسجيل الأنواع الأساسية
        checker.register_copy_type("عدد".to_string()); // i64
        checker.register_copy_type("عشري".to_string()); // f64
        checker.register_copy_type("منطقي".to_string()); // bool
        checker.register_copy_type("حرف".to_string()); // char
        checker.register_copy_type("بايت".to_string()); // u8

        checker.register_send_type("عدد".to_string());
        checker.register_send_type("عشري".to_string());
        checker.register_send_type("منطقي".to_string());

        checker
    }

    /// تسجيل نوع كـ Copy
    pub fn register_copy_type(&mut self, type_name: String) {
        self.known_copy_types.insert(type_name.clone());
        self.type_bounds
            .entry(type_name)
            .or_default()
            .insert(OwnershipBound::Copy);
    }

    /// تسجيل نوع كـ Send
    pub fn register_send_type(&mut self, type_name: String) {
        self.known_send_types.insert(type_name.clone());
        self.type_bounds
            .entry(type_name)
            .or_default()
            .insert(OwnershipBound::Send);
    }

    /// هل نوع معروف كـ Copy؟
    pub fn is_copy(&self, type_name: &str) -> bool {
        self.known_copy_types.contains(type_name)
    }

    /// هل نوع معروف كـ Send؟
    pub fn is_send(&self, type_name: &str) -> bool {
        self.known_send_types.contains(type_name)
    }

    /// إضافة قيد لنوع
    pub fn add_bound(&mut self, type_name: String, bound: OwnershipBound) {
        self.type_bounds.entry(type_name).or_default().insert(bound);
    }

    /// التحقق من قيد لنوع
    pub fn check_bound(&self, type_name: &str, bound: &OwnershipBound) -> bool {
        self.type_bounds
            .get(type_name)
            .map_or(false, |bounds| bounds.contains(bound))
    }

    /// التحقق من توافق قيود النوع مع الاستخدام
    pub fn validate_generic_use(
        &self,
        type_name: &str,
        requires: &OwnershipBound,
    ) -> Result<(), String> {
        if self.check_bound(type_name, requires) {
            Ok(())
        } else {
            Err(format!(
                "النوع '{}' لا يستوفي القيد {:?}",
                type_name, requires
            ))
        }
    }
}

// ============================================================================
// 3. Deref Coercion — تحويل Dereference
// ============================================================================

/// أنواع تحويل Deref
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DerefCoercion {
    /// لا تحويل
    None,
    /// تحويل من &T إلى &T (identity)
    Identity,
    /// تحويل من &Vec<T> إلى &[T]
    VecToSlice,
    /// تحويل من &String إلى &str
    StringToStr,
    /// تحويل من &Box<T> إلى &T
    BoxToInner,
    /// تحويل متعدد (سلسلة تحويلات)
    Chained(Vec<DerefCoercion>),
}

/// فاحص تحويل Deref — يطابق Rust's Deref trait resolution
///
/// في Rust: التحويل عبر trait Deref يعتمد على:
/// 1. هل النوع يُنفذ trait Deref؟
/// 2. ما هو نوع الهدف (Target)؟
/// 3. هل هناك سلسلة تحويلات (Chained Coercion)؟
///
/// هذا الفاحص يدعم:
/// - Structural matching (بديل عن trait resolution الكامل)
/// - سلاسل التحويلات المتعددة
/// - تحويلات الت☥ (Unsized Coercions)
pub struct DerefCoercionChecker {
    /// قواعد التحويل المسجلة: (من_type_pattern, إلى_type, coercion)
    coercion_rules: Vec<(TypePattern, String, DerefCoercion)>,
    /// سجل أنواع Deref المُنفذة: نوع → Target
    deref_impls: HashMap<String, String>,
}

/// نمط نوع للتطابق البنيوي — بديل عن trait resolution الكامل
#[derive(Debug, Clone)]
pub enum TypePattern {
    /// نوع محدد بالاسم الكامل
    Exact(String),
    /// نوع عام: أي نوع يطابق الهيكل (مثل Vec<T>, Box<T>)
    Generic {
        /// اسم النوع الأساسي (مثل "Vec", "Box")
        base: String,
        /// عدد المعاملات النوعية
        num_params: usize,
    },
}

impl TypePattern {
    /// هل هذا النمط يطابق نوعاً معيناً؟
    pub fn matches(&self, type_name: &str) -> bool {
        match self {
            TypePattern::Exact(name) => name == type_name,
            TypePattern::Generic { base, num_params } => {
                // Match "Vec<T>", "Box<T>", "Rc<T>" etc.
                // Also match Arabic names like "قائمة<T>", "صندوق<T>"
                if type_name.starts_with(base) && type_name.ends_with('>') {
                    let params_str = &type_name[base.len()..];
                    // Count commas to determine number of parameters
                    if params_str.starts_with('<') && params_str.ends_with('>') {
                        let inner = &params_str[1..params_str.len() - 1];
                        let actual_params = if inner.is_empty() {
                            0
                        } else {
                            inner.split(',').count()
                        };
                        return actual_params == *num_params;
                    }
                }
                false
            }
        }
    }
}

impl DerefCoercionChecker {
    pub fn new() -> Self {
        let mut checker = Self {
            coercion_rules: Vec::new(),
            deref_impls: HashMap::new(),
        };

        // قواعد التحويل البنيوية — تطابق أنواعاً عامة
        checker.add_generic_rule("String", "str", DerefCoercion::StringToStr);
        checker.add_generic_rule("Vec", "[T]", DerefCoercion::VecToSlice);
        checker.add_generic_rule("Box", "T", DerefCoercion::BoxToInner);

        // تسجيل Deref implementations المعروفة
        checker.register_deref_impl("String".to_string(), "str".to_string());
        checker.register_deref_impl("Vec<T>".to_string(), "[T]".to_string());
        checker.register_deref_impl("Box<T>".to_string(), "T".to_string());
        checker.register_deref_impl("Rc<T>".to_string(), "T".to_string());
        checker.register_deref_impl("Arc<T>".to_string(), "T".to_string());
        checker.register_deref_impl("Cow<str>".to_string(), "str".to_string());

        checker
    }

    /// تسجيل Deref implementation
    pub fn register_deref_impl(&mut self, from: String, target: String) {
        self.deref_impls.insert(from, target);
    }

    /// إضافة قاعدة تحويل بنيوية
    fn add_generic_rule(&mut self, from_base: &str, to: &str, coercion: DerefCoercion) {
        self.coercion_rules.push((
            TypePattern::Generic {
                base: from_base.to_string(),
                num_params: 1,
            },
            to.to_string(),
            coercion,
        ));
    }

    /// إضافة قاعدة تحويل بنمط نوع
    pub fn add_rule_with_pattern(
        &mut self,
        from_pattern: TypePattern,
        to: &str,
        coercion: DerefCoercion,
    ) {
        self.coercion_rules
            .push((from_pattern, to.to_string(), coercion));
    }

    /// البحث عن تحويل من نوع إلى نوع — مع دعم التطابق البنيوي
    pub fn find_coercion(&self, from_type: &str, to_type: &str) -> DerefCoercion {
        // First check Deref impls (trait-based resolution)
        if let Some(target) = self.deref_impls.get(from_type) {
            if target == to_type {
                return self.classify_coercion(from_type, to_type);
            }
        }

        // Then check structural patterns
        for (pattern, target, coercion) in &self.coercion_rules {
            if pattern.matches(from_type) && target == to_type {
                return coercion.clone();
            }
        }

        // Same type = identity coercion
        if from_type == to_type {
            return DerefCoercion::Identity;
        }

        DerefCoercion::None
    }

    /// تصنيف نوع التحويل
    fn classify_coercion(&self, from_type: &str, to_type: &str) -> DerefCoercion {
        if from_type.contains("String") && to_type == "str" {
            DerefCoercion::StringToStr
        } else if from_type.starts_with("Vec") && to_type.starts_with('[') {
            DerefCoercion::VecToSlice
        } else if from_type.starts_with("Box") {
            DerefCoercion::BoxToInner
        } else {
            DerefCoercion::Identity
        }
    }

    /// هل يمكن تحويل النوع؟
    pub fn can_coerce(&self, from_type: &str, to_type: &str) -> bool {
        self.find_coercion(from_type, to_type) != DerefCoercion::None
    }

    /// تطبيق تحويل Deref على MIR
    pub fn apply_deref_coercion(
        &self,
        from_type: &str,
        to_type: &str,
        place: &Place,
        to_type_id: TypeId,
    ) -> Option<Rvalue> {
        match self.find_coercion(from_type, to_type) {
            DerefCoercion::StringToStr => Some(Rvalue::Dereference(to_type_id, place.clone())),
            DerefCoercion::VecToSlice => Some(Rvalue::Dereference(to_type_id, place.clone())),
            DerefCoercion::BoxToInner => Some(Rvalue::Dereference(to_type_id, place.clone())),
            DerefCoercion::Identity => Some(Rvalue::Use(
                to_type_id,
                Operand::Copy(to_type_id, place.clone()),
            )),
            DerefCoercion::None => None,
            DerefCoercion::Chained(chain) => {
                // Apply the first coercion in the chain
                if let Some(first) = chain.first() {
                    match first {
                        DerefCoercion::StringToStr
                        | DerefCoercion::VecToSlice
                        | DerefCoercion::BoxToInner => {
                            Some(Rvalue::Dereference(to_type_id, place.clone()))
                        }
                        DerefCoercion::Identity => Some(Rvalue::Use(
                            to_type_id,
                            Operand::Copy(to_type_id, place.clone()),
                        )),
                        _ => None,
                    }
                } else {
                    None
                }
            }
        }
    }

    /// التحقق من إمكانية سلسلة التحويلات
    /// في Rust: &Vec<T> → &[T] → &T (coercion chain)
    pub fn find_coercion_chain(
        &self,
        from_type: &str,
        to_type: &str,
    ) -> Option<Vec<DerefCoercion>> {
        // Direct coercion
        let direct = self.find_coercion(from_type, to_type);
        if direct != DerefCoercion::None {
            return Some(vec![direct]);
        }

        // Try chaining through known Deref impls
        for (intermediate, _) in &self.deref_impls.clone() {
            let first = self.find_coercion(from_type, intermediate);
            if first != DerefCoercion::None {
                let second = self.find_coercion(intermediate, to_type);
                if second != DerefCoercion::None {
                    return Some(vec![first, second]);
                }
            }
        }

        None
    }
}

// ============================================================================
// 4. Higher-Ranked Lifetimes — أعمار مرتبة أعلى
// ============================================================================

/// متغير منطقة مرتبة أعلى: `for<'a>`
#[derive(Debug, Clone)]
pub struct HigherRankedLifetime {
    /// اسم المنطقة المرتبطة
    pub binder_name: String,
    /// القيود على المنطقة
    pub bounds: Vec<LifetimeBound>,
}

/// قيد على منطقة
#[derive(Debug, Clone)]
pub enum LifetimeBound {
    /// 'a: 'b (a outlives b)
    Outlives(String, String),
    /// 'a: 'static
    Static(String),
    /// 'a: 'b + 'c
    OutlivesMultiple(String, Vec<String>),
}

/// نظام الأعمار المرتبة أعلى
pub struct HigherRankedLifetimeSystem {
    /// المناطق المرتبطة
    binders: Vec<HigherRankedLifetime>,
    /// القيود النشطة
    constraints: Vec<LifetimeBound>,
}

impl HigherRankedLifetimeSystem {
    pub fn new() -> Self {
        Self {
            binders: Vec::new(),
            constraints: Vec::new(),
        }
    }

    /// إضافة منطقة مرتبة أعلى
    pub fn add_binder(&mut self, name: String) {
        self.binders.push(HigherRankedLifetime {
            binder_name: name.clone(),
            bounds: Vec::new(),
        });
    }

    /// إضافة قيد على منطقة
    pub fn add_bound(&mut self, bound: LifetimeBound) {
        self.constraints.push(bound);
    }

    /// فحص ما إذا كان `for<'a> Fn(&'a T)` صالح
    /// في Rust: هذا يعني أن الدالة تعمل مع أي عمر
    pub fn validate_higher_ranked(
        &self,
        binder_name: &str,
        usage_constraints: &[LifetimeBound],
    ) -> Result<(), String> {
        // التحقق من أن جميع قيود الاستخدام متوافقة مع المنطقة المرتبطة
        for constraint in usage_constraints {
            match constraint {
                LifetimeBound::Outlives(a, _b) => {
                    // إذا 'a هو binder، يجب أن يكون الاستخدام متوافقاً
                    if a == binder_name {
                        // 'binder: 'b — يجب أن 'b يكون أقصر أو يساوي
                        // هذا صحيح دائماً لأن binder مرتبطة
                    }
                }
                LifetimeBound::Static(a) => {
                    if a == binder_name {
                        // for<'a> where 'a: 'static — هذا يكسر الربط
                        return Err(format!(
                            "المنطقة المرتبطة '{}' لا يمكن أن تكون 'static",
                            binder_name
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

// ============================================================================
// 5. Send/Sync Validation — التحقق من Send/Sync
// ============================================================================

/// فاحص Send/Sync — يطابق Rust's auto trait derivation
///
/// في Rust: Send و Sync هما auto traits:
/// - Send: يمكن نقل القيمة بين الخيوط
/// - Sync: يمكن مشاركة المرجع بين الخيوط
///
/// القاعدة البنيوية (مثل راست تماماً):
/// - جميع الأنواع البدائية: Send + Sync
/// - struct: Send إذا كل حقل Send، Sync إذا كل حقل Sync
/// - enum: Send إذا كل variant Send، Sync إذا كل variant Sync
/// - Box<T>: Send إذا T: Send
/// - Rc<T>: ليس Send (عداد مرجعي مشترك)
/// - Cell<T>: ليس Sync (تعديل عبر مرجع مشترك)
/// - Mutex<T>: Send + Sync إذا T: Send
pub struct SendSyncChecker {
    /// الأنواع المعروفة كـ Send
    send_types: HashSet<String>,
    /// الأنواع المعروفة كـ Sync
    sync_types: HashSet<String>,
    /// الأنواع المعروفة كـ NOT Send
    not_send_types: HashSet<String>,
    /// الأنواع المعروفة كـ NOT Sync
    not_sync_types: HashSet<String>,
    /// تعريفات الأنواع المركبة (struct/enum): اسم → أنواع الحقول
    composite_types: HashMap<String, Vec<String>>,
}

impl SendSyncChecker {
    pub fn new() -> Self {
        let mut checker = Self {
            send_types: HashSet::new(),
            sync_types: HashSet::new(),
            not_send_types: HashSet::new(),
            not_sync_types: HashSet::new(),
            composite_types: HashMap::new(),
        };

        // الأنواع البدائية: Send + Sync
        let basic_types = [
            "عدد",
            "عشري",
            "منطقي",
            "حرف",
            "بايت",
            "i8",
            "i16",
            "i32",
            "i64",
            "i128",
            "isize",
            "u8",
            "u16",
            "u32",
            "u64",
            "u128",
            "usize",
            "f32",
            "f64",
            "bool",
            "char",
            "str",
        ];
        for t in &basic_types {
            checker.send_types.insert(t.to_string());
            checker.sync_types.insert(t.to_string());
        }

        // الأنواع غير Send/Sync (مثل راست)
        checker.not_send_types.insert("Rc<T>".to_string());
        checker.not_sync_types.insert("Cell<T>".to_string());
        checker.not_sync_types.insert("RefCell<T>".to_string());
        checker.not_send_types.insert("Rc".to_string());
        checker.not_sync_types.insert("Cell".to_string());
        checker.not_sync_types.insert("RefCell".to_string());

        // Box<T>: Send إذا T: Send (تحقق لاحقاً)
        checker.send_types.insert("Box<T>".to_string());
        checker.send_types.insert("Box".to_string());
        // Arc<T>: Send + Sync
        checker.send_types.insert("Arc<T>".to_string());
        checker.sync_types.insert("Arc<T>".to_string());
        checker.send_types.insert("Arc".to_string());
        checker.sync_types.insert("Arc".to_string());
        // Mutex<T>: Send + Sync إذا T: Send
        checker.send_types.insert("Mutex<T>".to_string());
        checker.sync_types.insert("Mutex<T>".to_string());

        checker
    }

    /// هل نوع Send؟ (مع فحص بنيوي)
    pub fn is_send(&self, type_name: &str) -> bool {
        // Check explicit not-send first
        if self.not_send_types.contains(type_name) {
            return false;
        }
        // Check explicit send
        if self.send_types.contains(type_name) {
            return true;
        }
        // Structural check: composite type is Send if all fields are Send
        if let Some(fields) = self.composite_types.get(type_name) {
            return fields.iter().all(|f| self.is_send(f));
        }
        // Check generic base (e.g., "Vec<i64>" → check "Vec")
        if let Some(base) = type_name.split('<').next() {
            if self.not_send_types.iter().any(|ns| ns.starts_with(base)) {
                return false;
            }
        }
        // Conservative: unknown types are NOT Send
        false
    }

    /// هل نوع Sync؟ (مع فحص بنيوي)
    pub fn is_sync(&self, type_name: &str) -> bool {
        if self.not_sync_types.contains(type_name) {
            return false;
        }
        if self.sync_types.contains(type_name) {
            return true;
        }
        if let Some(fields) = self.composite_types.get(type_name) {
            return fields.iter().all(|f| self.is_sync(f));
        }
        if let Some(base) = type_name.split('<').next() {
            if self.not_sync_types.iter().any(|ns| ns.starts_with(base)) {
                return false;
            }
        }
        false
    }

    /// تسجيل نوع مركب (struct/enum) مع أنواع حقوله
    pub fn register_composite_type(&mut self, type_name: String, field_types: Vec<String>) {
        self.composite_types.insert(type_name, field_types);
    }

    /// تسجيل نوع كـ Send
    pub fn register_send(&mut self, type_name: String) {
        self.send_types.insert(type_name);
    }

    /// تسجيل نوع كـ Sync
    pub fn register_sync(&mut self, type_name: String) {
        self.sync_types.insert(type_name);
    }

    /// تسجيل نوع كـ NOT Send
    pub fn register_not_send(&mut self, type_name: String) {
        self.not_send_types.insert(type_name);
    }

    /// تسجيل نوع كـ NOT Sync
    pub fn register_not_sync(&mut self, type_name: String) {
        self.not_sync_types.insert(type_name);
    }

    /// التحقق من أن نوع يمكن نقله بين الخيوط
    pub fn validate_send(&self, type_name: &str, context: &str) -> Result<(), String> {
        if self.is_send(type_name) {
            Ok(())
        } else {
            Err(format!(
                "النوع '{}' لا يحقق Send — لا يمكن نقله بين الخيوط في سياق '{}'",
                type_name, context
            ))
        }
    }

    /// التحقق من أن نوع يمكن مشاركته بين الخيوط
    pub fn validate_sync(&self, type_name: &str, context: &str) -> Result<(), String> {
        if self.is_sync(type_name) {
            Ok(())
        } else {
            Err(format!(
                "النوع '{}' لا يحقق Sync — لا يمكن مشاركته بين الخيوط في سياق '{}'",
                type_name, context
            ))
        }
    }

    /// التحقق البنيوي: هل نوع مركب Send؟
    pub fn derive_send(&self, field_types: &[String]) -> bool {
        field_types.iter().all(|f| self.is_send(f))
    }

    /// التحقق البنيوي: هل نوع مركب Sync؟
    pub fn derive_sync(&self, field_types: &[String]) -> bool {
        field_types.iter().all(|f| self.is_sync(f))
    }
}

// ============================================================================
// Comprehensive Advanced Ownership System — نظام الملكية المتقدم الشامل
// ============================================================================

/// يجمع كل ميزات الملكية المتقدمة
pub struct AdvancedOwnershipSystem {
    pub pattern_analyzer: PatternOwnershipAnalyzer,
    pub generic_checker: GenericOwnershipChecker,
    pub deref_checker: DerefCoercionChecker,
    pub higher_ranked: HigherRankedLifetimeSystem,
    pub send_sync: SendSyncChecker,
}

impl AdvancedOwnershipSystem {
    pub fn new() -> Self {
        Self {
            pattern_analyzer: PatternOwnershipAnalyzer::new(),
            generic_checker: GenericOwnershipChecker::new(),
            deref_checker: DerefCoercionChecker::new(),
            higher_ranked: HigherRankedLifetimeSystem::new(),
            send_sync: SendSyncChecker::new(),
        }
    }

    /// تحليل شامل لجملة match
    pub fn analyze_match(
        &mut self,
        subject_type: &str,
        patterns: &[Pattern],
        ownership: &mut OwnershipSystem,
    ) -> Result<Vec<Vec<LocalId>>, Vec<String>> {
        let mut all_bound_vars = Vec::new();
        let mut errors = Vec::new();
        let is_copy = self.generic_checker.is_copy(subject_type);

        for pattern in patterns {
            match self
                .pattern_analyzer
                .analyze_pattern(pattern, is_copy, ownership)
            {
                Ok(vars) => all_bound_vars.push(vars),
                Err(e) => errors.push(format!("{}", e)),
            }
        }

        if errors.is_empty() {
            Ok(all_bound_vars)
        } else {
            Err(errors)
        }
    }

    /// التحقق من إمكانية إرسال نوع
    pub fn validate_send(&self, type_name: &str, context: &str) -> Result<(), String> {
        self.send_sync.validate_send(type_name, context)
    }

    /// التحقق من تحويل Deref
    pub fn can_deref_coerce(&self, from: &str, to: &str) -> bool {
        self.deref_checker.can_coerce(from, to)
    }

    /// التحقق من قيد عام
    pub fn check_generic_bound(
        &self,
        type_name: &str,
        bound: &OwnershipBound,
    ) -> Result<(), String> {
        self.generic_checker.validate_generic_use(type_name, bound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_copy_type_detection() {
        let checker = GenericOwnershipChecker::new();
        assert!(checker.is_copy("عدد"));
        assert!(checker.is_copy("منطقي"));
        assert!(!checker.is_copy("نص"));
    }

    #[test]
    fn test_deref_coercion() {
        let checker = DerefCoercionChecker::new();
        assert!(checker.can_coerce("String", "str"));
        assert!(checker.can_coerce("Box<T>", "T"));
        assert!(checker.can_coerce("عدد", "عدد")); // identity
        assert!(!checker.can_coerce("عدد", "نص"));
    }

    #[test]
    fn test_send_sync() {
        let checker = SendSyncChecker::new();
        assert!(checker.is_send("عدد"));
        assert!(checker.is_sync("منطقي"));
    }

    #[test]
    fn test_pattern_variable() {
        let pattern = Pattern::Variable {
            name: "x".to_string(),
            local_id: 0,
        };
        let mut analyzer = PatternOwnershipAnalyzer::new();
        let mut ownership = OwnershipSystem::new();
        ownership.declare_variable(0, "x", true, crate::ast::Span::new(1, 1));

        // Copy type
        let vars = analyzer
            .analyze_pattern(&pattern, true, &mut ownership)
            .unwrap();
        assert_eq!(vars.len(), 1);
        assert_eq!(analyzer.copied_vars().len(), 1);
        assert_eq!(analyzer.moved_vars().len(), 0);
    }

    #[test]
    fn test_pattern_move() {
        let pattern = Pattern::Variable {
            name: "x".to_string(),
            local_id: 0,
        };
        let mut analyzer = PatternOwnershipAnalyzer::new();
        let mut ownership = OwnershipSystem::new();
        ownership.declare_variable(0, "x", true, crate::ast::Span::new(1, 1));

        // Move type
        let vars = analyzer
            .analyze_pattern(&pattern, false, &mut ownership)
            .unwrap();
        assert_eq!(vars.len(), 1);
        assert_eq!(analyzer.moved_vars().len(), 1);
        assert_eq!(analyzer.copied_vars().len(), 0);
    }

    #[test]
    fn test_pattern_struct() {
        let pattern = Pattern::Struct {
            struct_name: "Point".to_string(),
            fields: vec![
                (
                    "x".to_string(),
                    Pattern::Variable {
                        name: "a".to_string(),
                        local_id: 1,
                    },
                ),
                (
                    "y".to_string(),
                    Pattern::Variable {
                        name: "b".to_string(),
                        local_id: 2,
                    },
                ),
            ],
        };
        let mut analyzer = PatternOwnershipAnalyzer::new();
        let mut ownership = OwnershipSystem::new();
        ownership.declare_variable(1, "a", true, crate::ast::Span::new(1, 1));
        ownership.declare_variable(2, "b", true, crate::ast::Span::new(1, 1));

        let vars = analyzer
            .analyze_pattern(&pattern, true, &mut ownership)
            .unwrap();
        assert_eq!(vars.len(), 2);
    }

    #[test]
    fn test_higher_ranked_lifetime() {
        let mut system = HigherRankedLifetimeSystem::new();
        system.add_binder("'a".to_string());

        let result = system.validate_higher_ranked("'a", &[]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_advanced_system() {
        let system = AdvancedOwnershipSystem::new();
        assert!(system.can_deref_coerce("String", "str"));
        assert!(system.validate_send("عدد", "thread").is_ok());
    }
}
