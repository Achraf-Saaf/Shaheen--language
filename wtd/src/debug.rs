// ============================================================================
// نظام التصحيح الشامل (Comprehensive Debug System) - شاهين
// Comprehensive Debug System for Shahin LLVM Engine
// ============================================================================

use crate::shahin::*;
use crate::ast::*;
use crate::semantic::ShahinType;
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Display, Formatter};
use std::sync::atomic::{AtomicUsize, Ordering};

// ============================================================================
// مستويات التصحيح (Debug Levels)
// ============================================================================

/// مستويات التصحيح المتاحة
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DebugLevel {
    /// لا يوجد تصحيح
    Off = 0,
    /// أخطاء فقط
    Error = 1,
    /// تحذيرات وأخطاء
    Warning = 2,
    /// معلومات عامة
    Info = 3,
    /// تفاصيل دقيقة
    Verbose = 4,
    /// تصحيح كامل
    Trace = 5,
}

impl Default for DebugLevel {
    fn default() -> Self {
        DebugLevel::Info
    }
}

impl Display for DebugLevel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            DebugLevel::Off => write!(f, "OFF"),
            DebugLevel::Error => write!(f, "ERROR"),
            DebugLevel::Warning => write!(f, "WARNING"),
            DebugLevel::Info => write!(f, "INFO"),
            DebugLevel::Verbose => write!(f, "VERBOSE"),
            DebugLevel::Trace => write!(f, "TRACE"),
        }
    }
}

// ============================================================================
// فئات التصحيح (Debug Categories)
// ============================================================================

/// فئات التصحيح المختلفة
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebugCategory {
    /// الذاكرة
    Memory,
    /// الأنواع
    Types,
    /// الملكية والاستعارة
    Ownership,
    /// تخصيص الموارد
    Allocation,
    /// تحويل الأنواع
    Casting,
    /// المتجهات (SIMD)
    Vectorization,
    /// المصفوفات
    Arrays,
    /// التحسينات
    Optimization,
    /// إنشاء الكود
    CodeGen,
    /// التحليل الدلالي
    Semantic,
    /// التحليل اللغوي
    Parsing,
    /// الأداء
    Performance,
    /// الهروب
    Escape,
    /// التخصيص العام
    General,
}

impl DebugCategory {
    /// الحصول على اسم الفئة بالعربية
    pub fn name_ar(&self) -> &'static str {
        match self {
            DebugCategory::Memory => "الذاكرة",
            DebugCategory::Types => "الأنواع",
            DebugCategory::Ownership => "الملكية",
            DebugCategory::Allocation => "تخصيص الموارد",
            DebugCategory::Casting => "تحويل الأنواع",
            DebugCategory::Vectorization => "المتجهات",
            DebugCategory::Arrays => "المصفوفات",
            DebugCategory::Optimization => "التحسينات",
            DebugCategory::CodeGen => "إنشاء الكود",
            DebugCategory::Semantic => "التحليل الدلالي",
            DebugCategory::Parsing => "التحليل اللغوي",
            DebugCategory::Performance => "الأداء",
            DebugCategory::Escape => "التحليل الهروبي",
            DebugCategory::General => "عام",
        }
    }

    /// الحصول على اسم الفئة بالإنجليزية
    pub fn name_en(&self) -> &'static str {
        match self {
            DebugCategory::Memory => "Memory",
            DebugCategory::Types => "Types",
            DebugCategory::Ownership => "Ownership",
            DebugCategory::Allocation => "Allocation",
            DebugCategory::Casting => "Casting",
            DebugCategory::Vectorization => "Vectorization",
            DebugCategory::Arrays => "Arrays",
            DebugCategory::Optimization => "Optimization",
            DebugCategory::CodeGen => "CodeGen",
            DebugCategory::Semantic => "Semantic",
            DebugCategory::Parsing => "Parsing",
            DebugCategory::Performance => "Performance",
            DebugCategory::Escape => "Escape",
            DebugCategory::General => "General",
        }
    }
}

// ============================================================================
// رسالة التصحيح (Debug Message)
// ============================================================================

/// رسالة تصحيح واحدة
#[derive(Debug, Clone)]
pub struct DebugMessage {
    /// مستوى الرسالة
    pub level: DebugLevel,
    /// فئة الرسالة
    pub category: DebugCategory,
    /// الرسالة نفسها
    pub message: String,
    /// اسم الملف
    pub file: Option<String>,
    /// رقم السطر
    pub line: Option<usize>,
    /// اسم الدالة
    pub function: Option<String>,
    /// الطابع الزمني
    pub timestamp: std::time::Instant,
}

impl DebugMessage {
    /// إنشاء رسالة تصحيح جديدة
    pub fn new(level: DebugLevel, category: DebugCategory, message: impl Into<String>) -> Self {
        Self {
            level,
            category,
            message: message.into(),
            file: None,
            line: None,
            function: None,
            timestamp: std::time::Instant::now(),
        }
    }

    /// إضافة معلومات الموقع
    pub fn with_location(mut self, file: impl Into<String>, line: usize, function: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self.line = Some(line);
        self.function = Some(function.into());
        self
    }

    /// تنسيق الرسالة النهائية
    pub fn format(&self) -> String {
        let mut output = String::new();
        
        // الوقت
        let elapsed = self.timestamp.elapsed();
        output.push_str(&format!("[{:>10.6}] ", elapsed.as_secs_f64()));
        
        // المستوى
        output.push_str(&format!("[{:<8}] ", self.level));
        
        // الفئة
        output.push_str(&format!("[{:<12}] ", self.category.name_en()));
        
        // الرسالة
        output.push_str(&self.message);
        
        // الموقع
        if let (Some(file), Some(line), Some(func)) = (&self.file, self.line, &self.function) {
            output.push_str(&format!("\n  --> {}:{} in {}", file, line, func));
        }
        
        output
    }
}

// ============================================================================
// منسق التصحيح (Debug Formatter)
// ============================================================================

/// منسق التصحيح - يوفر تنسيق موحد للمخرجات
pub struct DebugFormatter {
    /// مستوى التصحيح الحالي
    pub level: DebugLevel,
    /// الفئات المفعلة
    enabled_categories: HashSet<DebugCategory>,
    /// عدد الرسائل
    message_count: HashMap<DebugLevel, AtomicUsize>,
    /// تفعيل الألوان
    use_colors: bool,
}

impl DebugFormatter {
    /// إنشاء منسق تصحيح جديد
    pub fn new(level: DebugLevel) -> Self {
        let mut enabled = HashSet::new();
        enabled.insert(DebugCategory::General);
        
        Self {
            level,
            enabled_categories: enabled,
            message_count: HashMap::new(),
            use_colors: true,
        }
    }

    /// تفعيل فئة معينة
    pub fn enable_category(&mut self, category: DebugCategory) {
        self.enabled_categories.insert(category);
    }

    /// تعطيل فئة معينة
    pub fn disable_category(&mut self, category: DebugCategory) {
        self.enabled_categories.remove(&category);
    }

    /// التحقق من تفعيل الفئة
    pub fn is_category_enabled(&self, category: DebugCategory) -> bool {
        self.enabled_categories.contains(&category)
    }

    /// طباعة رسالة تصحيح
    pub fn log(&mut self, msg: &DebugMessage) {
        if msg.level <= self.level && self.is_category_enabled(msg.category) {
            // تحديث العداد
            let counter = self.message_count
                .entry(msg.level)
                .or_insert_with(|| AtomicUsize::new(0));
            counter.fetch_add(1, Ordering::Relaxed);
            
            // الطباعة
            if self.use_colors {
                self.log_with_colors(msg);
            } else {
                println!("{}", msg.format());
            }
        }
    }

    /// الطباعة بالألوان
    fn log_with_colors(&self, msg: &DebugMessage) {
        let color = match msg.level {
            DebugLevel::Off => "\x1b[90m",       // رمادي
            DebugLevel::Error => "\x1b[31;1m",   // أحمر ساطع
            DebugLevel::Warning => "\x1b[33;1m", // أصفر ساطع
            DebugLevel::Info => "\x1b[36m",      // سيان
            DebugLevel::Verbose => "\x1b[32m",  // أخضر
            DebugLevel::Trace => "\x1b[35m",     // ماغنتا
        };
        
        let reset = "\x1b[0m";
        
        println!("{}{}{}", color, msg.format(), reset);
    }

    /// الحصول على إحصائيات الرسائل
    pub fn get_stats(&self) -> String {
        let mut stats = String::from("=== إحصائيات التصحيح / Debug Stats ===\n");
        
        for (level, count) in &self.message_count {
            stats.push_str(&format!("  {:?}: {}\n", level, count.load(Ordering::Relaxed)));
        }
        
        stats
    }
}

// ============================================================================
// مدير التصحيح (Debug Manager)
// ============================================================================

/// مدير التصحيح الرئيسي
pub struct DebugManager {
    /// منسق التصحيح
    formatter: DebugFormatter,
    /// تفعيل التصحيح
    enabled: bool,
    /// سجل الرسائل
    message_log: Vec<DebugMessage>,
    /// الحد الأقصى للسجل
    max_log_size: usize,
}

impl DebugManager {
    /// إنشاء مدير تصحيح جديد
    pub fn new(level: DebugLevel) -> Self {
        Self {
            formatter: DebugFormatter::new(level),
            enabled: level != DebugLevel::Off,
            message_log: Vec::new(),
            max_log_size: 10000,
        }
    }

    /// تفعيل/تعطيل التصحيح
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// تعيين مستوى التصحيح
    pub fn set_level(&mut self, level: DebugLevel) {
        self.formatter.level = level;
        self.enabled = level != DebugLevel::Off;
    }

    /// تفعيل فئة
    pub fn enable_category(&mut self, category: DebugCategory) {
        self.formatter.enable_category(category);
    }

    /// تسجيل رسالة
    pub fn log(&mut self, level: DebugLevel, category: DebugCategory, message: impl Into<String>) {
        if !self.enabled {
            return;
        }
        
        let msg = DebugMessage::new(level, category, message);
        self.formatter.log(&msg);
        
        // إضافة للسجل
        if self.message_log.len() < self.max_log_size {
            self.message_log.push(msg);
        }
    }

    /// تسجيل رسالة مع سياق
    pub fn log_with_context(
        &mut self,
        level: DebugLevel,
        category: DebugCategory,
        message: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        function: impl Into<String>,
    ) {
        if !self.enabled {
            return;
        }
        
        let msg = DebugMessage::new(level, category, message)
            .with_location(file, line, function);
        
        self.formatter.log(&msg);
        
        if self.message_log.len() < self.max_log_size {
            self.message_log.push(msg);
        }
    }

    /// طباعة خطأ
    pub fn error(&mut self, category: DebugCategory, message: impl Into<String>) {
        self.log(DebugLevel::Error, category, message);
    }

    /// طباعة تحذير
    pub fn warning(&mut self, category: DebugCategory, message: impl Into<String>) {
        self.log(DebugLevel::Warning, category, message);
    }

    /// طباعة معلومات
    pub fn info(&mut self, category: DebugCategory, message: impl Into<String>) {
        self.log(DebugLevel::Info, category, message);
    }

    /// طباعة تفاصيل
    pub fn verbose(&mut self, category: DebugCategory, message: impl Into<String>) {
        self.log(DebugLevel::Verbose, category, message);
    }

    /// طباعة تتبع
    pub fn trace(&mut self, category: DebugCategory, message: impl Into<String>) {
        self.log(DebugLevel::Trace, category, message);
    }

    /// الحصول على سجل الرسائل
    pub fn get_log(&self) -> &[DebugMessage] {
        &self.message_log
    }

    /// مسح السجل
    pub fn clear_log(&mut self) {
        self.message_log.clear();
    }

    /// الحصول على الإحصائيات
    pub fn get_stats(&self) -> String {
        self.formatter.get_stats()
    }
}

// ============================================================================
// دوال مساعدة للـ Debug
// ============================================================================

/// طباعة حالة AllocationMode
pub fn debug_allocation_mode(mode: &AllocationMode) -> String {
    match mode {
        AllocationMode::Safe => "Safe (آمن)".to_string(),
        AllocationMode::Unsafe => "Unsafe (غير آمن)".to_string(),
        AllocationMode::Hybrid { allow_stack_allocation, allow_manual_free, enable_borrow_checking } => {
            format!(
                "Hybrid (هجين) - Stack: {}, ManualFree: {}, BorrowCheck: {}",
                allow_stack_allocation, allow_manual_free, enable_borrow_checking
            )
        }
        AllocationMode::Performance { prefer_stack, enable_arenas, enable_pools, stack_size_limit } => {
            format!(
                "Performance (أداء) - Stack: {}, Arenas: {}, Pools: {}, Limit: {}",
                prefer_stack, enable_arenas, enable_pools, stack_size_limit
            )
        }
    }
}

/// طباعة حالة Lifetime
pub fn debug_lifetime(lifetime: &Lifetime) -> String {
    match lifetime {
        Lifetime::Static => "Static (ثابت)".to_string(),
        Lifetime::Function => "Function (دالة)".to_string(),
        Lifetime::Block => "Block (كتلة)".to_string(),
        Lifetime::Temporary => "Temporary (مؤقت)".to_string(),
        Lifetime::Manual => "Manual (يدوي)".to_string(),
    }
}

/// طباعة EscapeStatus
pub fn debug_escape_status(status: &EscapeStatus) -> String {
    match status {
        EscapeStatus::NoEscape => "NoEscape (لا يهرب)".to_string(),
        EscapeStatus::Escapes => "Escapes (يهرب)".to_string(),
    }
}

/// طباعة VectorType
pub fn debug_vector_type(vt: &VectorType) -> String {
    match vt {
        VectorType::Float32x4 => "Float32x4 (4 × float32)".to_string(),
        VectorType::Float32x8 => "Float32x8 (8 × float32)".to_string(),
        VectorType::Float64x2 => "Float64x2 (2 × float64)".to_string(),
        VectorType::Float64x4 => "Float64x4 (4 × float64)".to_string(),
        VectorType::Int32x4 => "Int32x4 (4 × int32)".to_string(),
        VectorType::Int32x8 => "Int32x8 (8 × int32)".to_string(),
        VectorType::Int64x2 => "Int64x2 (2 × int64)".to_string(),
        VectorType::Int64x4 => "Int64x4 (4 × int64)".to_string(),
    }
}

/// طباعة CastKind
pub fn debug_cast_kind(kind: &CastKind) -> String {
    match kind {
        CastKind::IntToFloat => "Int → Float".to_string(),
        CastKind::FloatToInt => "Float → Int".to_string(),
        CastKind::IntToPointer => "Int → Pointer".to_string(),
        CastKind::PointerToInt => "Pointer → Int".to_string(),
        CastKind::PointerToPointer => "Pointer → Pointer".to_string(),
        CastKind::BitCast => "BitCast (تحويل بت)".to_string(),
        CastKind::IntPromotion => "Int Promotion (ترقية int)".to_string(),
        CastKind::FloatPromotion => "Float Promotion (ترقية float)".to_string(),
        CastKind::SignedToUnsigned => "Signed → Unsigned".to_string(),
        CastKind::UnsignedToSigned => "Unsigned → Signed".to_string(),
        CastKind::Truncation => "Truncation (قص)".to_string(),
        CastKind::ZeroExtension => "Zero Extension (تمديد صفري)".to_string(),
        CastKind::SignExtension => "Sign Extension (تمديد الإشارة)".to_string(),
    }
}

/// طباعة OptimizationLevel
pub fn debug_optimization_level(level: &OptimizationLevel) -> String {
    match level {
        OptimizationLevel::None => "None (بدون تحسين)".to_string(),
        OptimizationLevel::Basic => "Basic (أساسي)".to_string(),
        OptimizationLevel::Standard => "Standard (قياسي)".to_string(),
        OptimizationLevel::Aggressive => "Aggressive (عدواني)".to_string(),
        OptimizationLevel::Extreme => "Extreme (قصوى)".to_string(),
    }
}

/// طباعة AllocationInfo
pub fn debug_allocation_info<'ctx>(info: &AllocationInfo<'ctx>) -> String {
    format!(
        "AllocationInfo {{\n  name: {},\n  size: {} bytes,\n  mode: {},\n  lifetime: {},\n  is_stack: {}\n}}",
        info.name,
        info.size,
        debug_allocation_mode(&info.mode),
        debug_lifetime(&info.lifetime),
        info.is_stack_allocated
    )
}

/// طباعة VectorInfo
pub fn debug_vector_info(info: &VectorInfo) -> String {
    format!(
        "VectorInfo {{\n  type: {},\n  elements: {},\n  element_size: {} bytes,\n  total_size: {} bytes\n}}",
        debug_vector_type(&info.vec_type),
        info.element_count,
        info.element_size,
        info.total_size
    )
}

/// طباعة CastInfo
pub fn debug_cast_info(info: &CastInfo) -> String {
    format!(
        "CastInfo {{\n  from: {:?},\n  to: {:?},\n  kind: {},\n  explicit: {},\n  safe: {}\n}}",
        info.from_type,
        info.to_type,
        debug_cast_kind(&info.cast_kind),
        info.is_explicit,
        info.is_safe
    )
}

/// طباعة TypeInfo
pub fn debug_type_info(info: &TypeInfo) -> String {
    format!(
        "TypeInfo {{\n  llvm_name: {},\n  Shahin_type: {:?},\n  size: {} bytes,\n  alignment: {},\n  is_pointer: {},\n  is_reference: {},\n  is_mutable: {}\n}}",
        info.llvm_type_name,
        info.Shahin_type,
        info.size,
        info.alignment,
        info.is_pointer,
        info.is_reference,
        info.is_mutable
    )
}

/// طباعة OwnershipInfo
pub fn debug_ownership_info(info: &OwnershipInfo) -> String {
    format!(
        "OwnershipInfo {{\n  owner: {},\n  borrowers: {:?},\n  borrowed_from: {:?},\n  is_mutably_borrowed: {}\n}}",
        info.owner,
        info.borrowers,
        info.borrowed_from,
        info.is_mutably_borrowed
    )
}

/// طباعة BorrowInfo
pub fn debug_borrow_info(info: &BorrowInfo) -> String {
    format!(
        "BorrowInfo {{\n  borrower: {},\n  is_mutable: {},\n  scope_level: {}\n}}",
        info.borrower,
        info.is_mutable,
        info.scope_level
    )
}

/// طباعة ArrayInfo
pub fn debug_array_info<'ctx>(info: &ArrayInfo<'ctx>) -> String {
    format!(
        "ArrayInfo {{\n  dimensions: {:?},\n  total_size: {} bytes,\n  is_fixed_size: {},\n  is_multi_dimensional: {}\n}}",
        info.dimensions,
        info.total_size,
        info.is_fixed_size,
        info.is_multi_dimensional
    )
}

/// طباعة ConstantValue
pub fn debug_constant_value(value: &ConstantValue) -> String {
    match value {
        ConstantValue::Int(i) => format!("Int({})", i),
        ConstantValue::Float(f) => format!("Float({})", f),
        ConstantValue::Bool(b) => format!("Bool({})", b),
        ConstantValue::String(s) => format!("String(\"{}\")", s),
    }
}

/// طباعة CastRules
pub fn debug_cast_rules_str(rules: &CastRules) -> String {
    format!(
        "CastRules {{\n  allow_implicit_casts: {},\n  allow_unsafe_casts: {},\n  specific_rules_count: {}\n}}",
        rules.allow_implicit_casts,
        rules.allow_unsafe_casts,
        rules.specific_rules.len()
    )
}

/// طباعة BorrowRules
pub fn debug_borrow_rules(rules: &BorrowRules) -> String {
    format!(
        "BorrowRules {{\n  allow_multiple_immutable: {},\n  allow_mutable_borrow: {},\n  enforce_lifetime: {}\n}}",
        rules.allow_multiple_immutable,
        rules.allow_mutable_borrow,
        rules.enforce_lifetime
    )
}

// ============================================================================
//traits الـ Debug المخصصة
// ============================================================================

/// Trait للـ Debug لجميع أنواع شاهين
pub trait ShahinDebug {
    /// طباعة معلومات التصحيح
    fn debug(&self) -> String;
    
    /// طباعة مختصرة
    fn debug_short(&self) -> String;
}

impl ShahinDebug for AllocationMode {
    fn debug(&self) -> String {
        debug_allocation_mode(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            AllocationMode::Safe => "Safe".to_string(),
            AllocationMode::Unsafe => "Unsafe".to_string(),
            AllocationMode::Hybrid { .. } => "Hybrid".to_string(),
            AllocationMode::Performance { .. } => "Perf".to_string(),
        }
    }
}

impl ShahinDebug for Lifetime {
    fn debug(&self) -> String {
        debug_lifetime(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            Lifetime::Static => "Static".to_string(),
            Lifetime::Function => "Func".to_string(),
            Lifetime::Block => "Block".to_string(),
            Lifetime::Temporary => "Temp".to_string(),
            Lifetime::Manual => "Manual".to_string(),
        }
    }
}

impl ShahinDebug for EscapeStatus {
    fn debug(&self) -> String {
        debug_escape_status(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            EscapeStatus::NoEscape => "NoEsc".to_string(),
            EscapeStatus::Escapes => "Esc".to_string(),
        }
    }
}

impl ShahinDebug for VectorType {
    fn debug(&self) -> String {
        debug_vector_type(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            VectorType::Float32x4 => "f32x4".to_string(),
            VectorType::Float32x8 => "f32x8".to_string(),
            VectorType::Float64x2 => "f64x2".to_string(),
            VectorType::Float64x4 => "f64x4".to_string(),
            VectorType::Int32x4 => "i32x4".to_string(),
            VectorType::Int32x8 => "i32x8".to_string(),
            VectorType::Int64x2 => "i64x2".to_string(),
            VectorType::Int64x4 => "i64x4".to_string(),
        }
    }
}

impl ShahinDebug for CastKind {
    fn debug(&self) -> String {
        debug_cast_kind(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            CastKind::IntToFloat => "i2f".to_string(),
            CastKind::FloatToInt => "f2i".to_string(),
            CastKind::IntToPointer => "i2p".to_string(),
            CastKind::PointerToInt => "p2i".to_string(),
            CastKind::PointerToPointer => "p2p".to_string(),
            CastKind::BitCast => "bit".to_string(),
            CastKind::IntPromotion => "iP".to_string(),
            CastKind::FloatPromotion => "fP".to_string(),
            CastKind::SignedToUnsigned => "s2u".to_string(),
            CastKind::UnsignedToSigned => "u2s".to_string(),
            CastKind::Truncation => "trunc".to_string(),
            CastKind::ZeroExtension => "zext".to_string(),
            CastKind::SignExtension => "sext".to_string(),
        }
    }
}

impl ShahinDebug for OptimizationLevel {
    fn debug(&self) -> String {
        debug_optimization_level(self)
    }
    
    fn debug_short(&self) -> String {
        match self {
            OptimizationLevel::None => "None".to_string(),
            OptimizationLevel::Basic => "Basic".to_string(),
            OptimizationLevel::Standard => "Std".to_string(),
            OptimizationLevel::Aggressive => "Agg".to_string(),
            OptimizationLevel::Extreme => "Ext".to_string(),
        }
    }
}

// ============================================================================
// System Debugger - مصحح الأخطاء العام
// ============================================================================

/// مصحح الأخطاء العام للنظام
pub struct SystemDebugger<'ctx> {
    /// مدير التصحيح
    debug_manager: DebugManager,
    /// تتبع التخصيصات
    allocation_tracker: AllocationTracker<'ctx>,
    /// تتبع الأداء
    performance_tracker: PerformanceTracker,
}

impl<'ctx> SystemDebugger<'ctx> {
    /// إنشاء مصحح أخطاء جديد
    pub fn new(level: DebugLevel) -> Self {
        Self {
            debug_manager: DebugManager::new(level),
            allocation_tracker: AllocationTracker::new(),
            performance_tracker: PerformanceTracker::new(),
        }
    }

    /// التصحيح ممكّن؟
    pub fn is_enabled(&self) -> bool {
        self.debug_manager.enabled
    }

    /// تعيين المستوى
    pub fn set_level(&mut self, level: DebugLevel) {
        self.debug_manager.set_level(level);
    }

    /// تسجيل تخصيص
    pub fn track_allocation(&mut self, name: &str, info: &AllocationInfo<'ctx>) {
        self.allocation_tracker.track(name, info);
        self.debug_manager.verbose(
            DebugCategory::Allocation,
            format!("Allocated: {} - {}", name, debug_allocation_info(info))
        );
    }

    /// تسجيل إلغاء تخصيص
    pub fn track_deallocation(&mut self, name: &str) {
        self.allocation_tracker.untrack(name);
        self.debug_manager.verbose(
            DebugCategory::Allocation,
            format!("Deallocated: {}", name)
        );
    }

    /// التحقق من تسرب الذاكرة
    pub fn check_memory_leaks(&self) -> Vec<String> {
        self.allocation_tracker.get_leaks()
    }

    /// بدء تتبع الأداء
    pub fn start_timer(&mut self, name: &str) {
        self.performance_tracker.start(name);
    }

    /// إيقاف تتبع الأداء
    pub fn stop_timer(&mut self, name: &str) {
        let duration = self.performance_tracker.stop(name);
        self.debug_manager.verbose(
            DebugCategory::Performance,
            format!("Timer '{}' completed in {:?}", name, duration)
        );
    }

    /// طباعة تقرير الذاكرة
    pub fn print_memory_report(&self) {
        println!("=== تقرير الذاكرة / Memory Report ===");
        println!("{}", self.allocation_tracker.get_report());
    }

    /// طباعة تقرير الأداء
    pub fn print_performance_report(&self) {
        println!("=== تقرير الأداء / Performance Report ===");
        println!("{}", self.performance_tracker.get_report());
    }

    /// دالة wrapper للتصحيح
    pub fn debug<M: Into<String>>(&mut self, category: DebugCategory, message: M) {
        self.debug_manager.info(category, message);
    }

    /// دالة wrapper للأخطاء
    pub fn error<M: Into<String>>(&mut self, category: DebugCategory, message: M) {
        self.debug_manager.error(category, message);
    }

    /// دالة wrapper للتحذيرات
    pub fn warn<M: Into<String>>(&mut self, category: DebugCategory, message: M) {
        self.debug_manager.warning(category, message);
    }
}

// ============================================================================
// Allocation Tracker - تتبع التخصيصات
// ============================================================================

///跟踪 التخصيصات للكشف عن تسرب الذاكرة
pub struct AllocationTracker<'ctx> {
    /// التخصيصات النشطة
    active_allocations: HashMap<String, AllocationInfo<'ctx>>,
    ///计数器
    total_allocations: usize,
    total_deallocations: usize,
}

impl<'ctx> AllocationTracker<'ctx> {
    pub fn new() -> Self {
        Self {
            active_allocations: HashMap::new(),
            total_allocations: 0,
            total_deallocations: 0,
        }
    }

    pub fn track(&mut self, name: &str, info: &AllocationInfo<'ctx>) {
        self.active_allocations.insert(name.to_string(), info.clone());
        self.total_allocations += 1;
    }

    pub fn untrack(&mut self, name: &str) {
        if self.active_allocations.remove(name).is_some() {
            self.total_deallocations += 1;
        }
    }

    pub fn get_leaks(&self) -> Vec<String> {
        self.active_allocations
            .keys()
            .cloned()
            .collect()
    }

    pub fn get_report(&self) -> String {
        format!(
            "Allocations: {}, Deallocations: {}, Active: {}",
            self.total_allocations,
            self.total_deallocations,
            self.active_allocations.len()
        )
    }
}

// ============================================================================
// Performance Tracker - تتبع الأداء
// ============================================================================

/// تتبع أداء النظام
pub struct PerformanceTracker {
    /// الأوقات النشطة
    active_timers: HashMap<String, std::time::Instant>,
    /// السجلات المكتملة
    completed_timers: Vec<TimerRecord>,
}

#[derive(Debug)]
struct TimerRecord {
    name: String,
    duration: std::time::Duration,
}

impl PerformanceTracker {
    pub fn new() -> Self {
        Self {
            active_timers: HashMap::new(),
            completed_timers: Vec::new(),
        }
    }

    pub fn start(&mut self, name: &str) {
        self.active_timers.insert(name.to_string(), std::time::Instant::now());
    }

    pub fn stop(&mut self, name: &str) -> std::time::Duration {
        if let Some(start) = self.active_timers.remove(name) {
            let duration = start.elapsed();
            self.completed_timers.push(TimerRecord {
                name: name.to_string(),
                duration,
            });
            duration
        } else {
            std::time::Duration::ZERO
        }
    }

    pub fn get_report(&self) -> String {
        let mut report = String::new();
        
        for record in &self.completed_timers {
            report.push_str(&format!(
                "  {}: {:?}\n",
                record.name, record.duration
            ));
        }
        
        if report.is_empty() {
            report = "  No timers recorded".to_string();
        }
        
        report
    }
}

// ============================================================================
// Unit Debug Traits
// ============================================================================

/// Trait للـ Debug للوحدات
pub trait UnitDebug {
    /// طباعة حالة الوحدة
    fn debug_unit(&self) -> String;
    
    /// التحقق من الصحة
    fn validate(&self) -> Result<(), String>;
}

// ============================================================================
// Debug Macros
// ============================================================================

/// ماكرو للتصحيح السريع
#[macro_export]
macro_rules! debug_shahin {
    ($dbg:expr, $category:expr, $($arg:tt)*) => {
        $dbg.debug($category, format!($($arg)*))
    };
}

/// ماكرو للأخطاء
#[macro_export]
macro_rules! error_shahin {
    ($dbg:expr, $category:expr, $($arg:tt)*) => {
        $dbg.error($category, format!($($arg)*))
    };
}

/// ماكرو للتحذيرات
#[macro_export]
macro_rules! warn_shahin {
    ($dbg:expr, $category:expr, $($arg:tt)*) => {
        $dbg.warn($category, format!($($arg)*))
    };
}

// ============================================================================
// Export
// ============================================================================

pub use DebugLevel::*;
pub use DebugCategory::*;
pub use debug_allocation_mode as dbg_mode;
pub use debug_lifetime as dbg_lifetime;
pub use debug_escape_status as dbg_escape;
pub use debug_vector_type as dbg_vector;
pub use debug_cast_kind as dbg_cast;
pub use debug_optimization_level as dbg_opt;
pub use debug_allocation_info as dbg_alloc;
pub use debug_type_info as dbg_type;
pub use debug_ownership_info as dbg_owner;
