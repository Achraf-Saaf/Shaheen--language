// المحلل الدلالي المُحسّن لمترجم لغة شاهين
// Enhanced Semantic Analyzer for Shahin Compiler

use std::collections::HashMap;
use crate::ast::*;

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

/// Represents a location in the source code (line, column)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn new(start: Position, end: Position) -> Self {
        Self { start, end }
    }
    
    pub fn merge(&self, other: &Span) -> Span {
        Span {
            start: self.start,
            end: other.end,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

impl std::fmt::Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{} - {}:{}", 
            self.start.line, self.start.column,
            self.end.line, self.end.column
        )
    }
}

// ==================== Type System ====================

/// أنواع البيانات الأساسية في لغة شاهين
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ShahinType {
    Number,     // عدد صحيح (سيتم اعتباره Int64 افتراضياً)
    Float,      // عدد عشري (سيتم اعتباره Float64 افتراضياً)
    Int32,      // عدد صحيح 32 بت
    Int64,      // عدد صحيح 64 بت
    Float32,    // عدد عشري 32 بت
    Float64,    // عدد عشري 64 بت
    Boolean,    // منطقي
    Str,        // نص
    Void,       // فارغ
    Function(Vec<ShahinType>, Box<ShahinType>), // دالة (معاملات، نوع الإرجاع)
    Array(Box<ShahinType>),                    // مصفوفة
    Pointer(Box<ShahinType>),                  // مؤشر
    Struct(String, Vec<(String, ShahinType)>), // هيكل (الاسم، قائمة الحقول المرتبة)
    Enum(String, Vec<String>),                // تعداد (اسم، المتغيرات)
    EnumVariant(String, String),              // متغير تعداد (اسم النوع، اسم المتغير)
    TypeVar(usize),                           // متغير نوع للاستدلال (Type Inference)
    Generic(String, Vec<ShahinType>),        // نوع عام مثل Pair<T, U>
    Unknown,    // غير معروف
}

impl std::fmt::Display for ShahinType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShahinType::Number | ShahinType::Int64 => write!(f, "عدد"),
            ShahinType::Int32 => write!(f, "عدد32"),
            ShahinType::Float | ShahinType::Float64 => write!(f, "عدد عشري"),
            ShahinType::Float32 => write!(f, "عدد عشري32"),
            ShahinType::Boolean => write!(f, "منطقي"),
            ShahinType::Str => write!(f, "نص"),
            ShahinType::Void => write!(f, "فارغ"),
            ShahinType::Function(params, ret) => {
                write!(f, "دالة(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}", p)?;
                }
                write!(f, ") -> {}", ret)
            }
            ShahinType::Array(t) => write!(f, "مصفوفة[{}]", t),
            ShahinType::Pointer(t) => write!(f, "مؤشر[{}]", t),
            ShahinType::Struct(name, fields) => {
                write!(f, "هيكل {} {{", name)?;
                for (i, (fname, ty)) in fields.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}: {}", fname, ty)?;
                }
                write!(f, "}}")
            }
            ShahinType::Enum(name, variants) => {
                write!(f, "نوع {} {{", name)?;
                for (i, v) in variants.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}", v)?;
                }
                write!(f, "}}")
            }
            ShahinType::EnumVariant(enum_name, variant_name) => {
                write!(f, "{}.{}", enum_name, variant_name)
            }
            ShahinType::TypeVar(id) => write!(f, "T{}", id),
            ShahinType::Generic(name, params) => {
                write!(f, "{}<", name)?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}", p)?;
                }
                write!(f, ">")
            }
            ShahinType::Unknown => write!(f, "غير معروف"),
        }
    }
}

impl ShahinType {
    pub fn is_primitive(&self) -> bool {
        matches!(self, 
            ShahinType::Number | ShahinType::Int32 | ShahinType::Int64 | 
            ShahinType::Float | ShahinType::Float32 | ShahinType::Float64 | 
            ShahinType::Boolean | ShahinType::Void | ShahinType::Unknown | ShahinType::TypeVar(_)
        )
    }
}

// ==================== Scope Management ====================

/// نطاق متغير
#[derive(Clone)]
#[allow(dead_code)]
struct Variable {
    name: String,
    var_type: ShahinType,
    // معلومات التخصيص (متناسقة مع شاهين)
    allocation_mode: AllocationMode,
    lifetime: Lifetime,
    escape_status: EscapeStatus,
}

/// نطاق (Scope) مع دعم التداخل الهرمي
#[derive(Clone)]
pub struct Scope {
    variables: HashMap<String, Variable>,
    parent: Option<Box<Scope>>,
    moved_variables: std::collections::HashSet<String>,
}

impl Scope {
    fn new() -> Self {
        Self {
            variables: HashMap::new(),
            parent: None,
            moved_variables: std::collections::HashSet::new(),
        }
    }

    fn new_child(parent: Box<Scope>) -> Self {
        Self {
            variables: HashMap::new(),
            parent: Some(parent),
            moved_variables: std::collections::HashSet::new(),
        }
    }

    fn define(&mut self, name: String, var_type: ShahinType) -> Result<(), String> {
        if self.variables.contains_key(&name) {
            return Err(format!("المتغير '{}' معرّف مسبقاً", name));
        }
        self.variables.insert(name.clone(), Variable { 
            name, 
            var_type,
            allocation_mode: AllocationMode::default(),
            lifetime: Lifetime::default(),
            escape_status: EscapeStatus::default(),
        });
        Ok(())
    }

    fn get(&self, name: &str) -> Option<ShahinType> {
        self.variables.get(name).map(|v| v.var_type.clone())
            .or_else(|| self.parent.as_ref().and_then(|p| p.get(name)))
    }



    /// تعيين حالة الهروب لمتغير
    fn set_escape_status(&mut self, name: &str, status: EscapeStatus) {
        if let Some(v) = self.variables.get_mut(name) {
            v.escape_status = status;
        } else if let Some(parent) = self.parent.as_mut() {
            parent.set_escape_status(name, status);
        }
    }



    #[allow(dead_code)]
    fn get_recursive(&self, name: &str) -> Option<(ShahinType, usize)> {
        // Returns type and scope depth
        if let Some(v) = self.variables.get(name) {
            return Some((v.var_type.clone(), 0));
        }
        if let Some(parent) = &self.parent {
            if let Some((ty, depth)) = parent.get_recursive(name) {
                return Some((ty, depth + 1));
            }
        }
        None
    }



    fn contains(&self, name: &str) -> bool {
        self.variables.contains_key(name) || self.parent.as_ref().map(|p| p.contains(name)).unwrap_or(false)
    }

    fn mark_moved(&mut self, name: &str) {
        self.moved_variables.insert(name.to_string());
    }

    fn is_moved(&self, name: &str) -> bool {
        self.moved_variables.contains(name) || self.parent.as_ref().map(|p| p.is_moved(name)).unwrap_or(false)
    }
}

// ==================== Error Handling ====================

/// خطأ دلالي مع معلومات الموقع
#[derive(Debug, Clone)]
pub struct SemanticError {
    pub message: String,
    pub span: Option<Span>,
    pub error_type: SemanticErrorType,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SemanticErrorType {
    UndefinedVariable,
    AlreadyDefined,
    TypeMismatch,
    InvalidOperation,
    InvalidArgument,
    ReturnOutsideFunction,
    InvalidBreak,
    InvalidContinue,
    OwnershipError,
}

impl std::fmt::Display for SemanticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(span) = &self.span {
            write!(f, "[{}] {}", span, self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}

impl std::error::Error for SemanticError {}

// ==================== Semantic Analyzer ====================

/// المحلل الدلالي المُحسّن - يعمل على AST مباشرة
pub struct SemanticAnalyzer {
    scopes: Vec<Scope>,
    errors: Vec<SemanticError>,
    current_function_return: Option<ShahinType>,
    in_loop: bool,
    in_async: bool,
    // Track defined functions for validation
    pub defined_functions: HashMap<String, (Vec<ShahinType>, ShahinType)>,
    // Track methods: StructName -> (MethodName -> (ParamTypes, ReturnType))
    struct_methods: HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>,
    // Added for type resolution
    pub structs: HashMap<String, Vec<(String, ShahinType)>>,
    enums: HashMap<String, Vec<String>>,
    
    // Type Inference Engine
    next_type_var: usize,
    type_subst: HashMap<usize, ShahinType>,
    
    // تتبع رقم السطر الحالي للمترجم
    current_line: usize,
}

impl SemanticAnalyzer {
    pub fn get_function_type(&self, name: &str) -> Option<(Vec<ShahinType>, ShahinType)> {
        self.defined_functions.get(name).cloned()
    }

    pub fn new() -> Self {
        let mut global_scope = Scope::new();
        
        // إضافة الدوال الرياضية القياسية
        let _ = global_scope.define("جيب".to_string(), ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)));
        let _ = global_scope.define("جيب_تمام".to_string(), ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)));
        let _ = global_scope.define("ظل".to_string(), ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)));
        let _ = global_scope.define("جذر".to_string(), ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Float)));
        let _ = global_scope.define("أس".to_string(), ShahinType::Function(vec![ShahinType::Number, ShahinType::Number], Box::new(ShahinType::Float)));
        let _ = global_scope.define("مطلق".to_string(), ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Number)));
        
        // دوال النصوص
        let _ = global_scope.define("طول_النص".to_string(), ShahinType::Function(vec![ShahinType::Str], Box::new(ShahinType::Number)));
        
        // دوال الطباعة والإدخال
        let _ = global_scope.define("اطبع".to_string(), ShahinType::Function(vec![ShahinType::Unknown], Box::new(ShahinType::Void)));
        let _ = global_scope.define("ادخل".to_string(), ShahinType::Function(vec![ShahinType::Unknown], Box::new(ShahinType::Void)));
        
        // دوال القوائم
        let _ = global_scope.define("انشئ_قائمة".to_string(), ShahinType::Function(vec![], Box::new(ShahinType::Array(Box::new(ShahinType::Number)))));
        let _ = global_scope.define("اضف".to_string(), ShahinType::Function(vec![ShahinType::Array(Box::new(ShahinType::Unknown)), ShahinType::Unknown], Box::new(ShahinType::Void)));
        let _ = global_scope.define("احذف".to_string(), ShahinType::Function(vec![ShahinType::Array(Box::new(ShahinType::Unknown)), ShahinType::Number], Box::new(ShahinType::Void)));
        let _ = global_scope.define("حجم".to_string(), ShahinType::Function(vec![ShahinType::Array(Box::new(ShahinType::Unknown))], Box::new(ShahinType::Number)));

        Self {
            scopes: vec![global_scope],
            errors: Vec::new(),
            current_function_return: None,
            in_loop: false,
            in_async: false,
            defined_functions: HashMap::new(),
            struct_methods: HashMap::new(),
            // Add these to facilitate type resolution
            structs: HashMap::new(),
            enums: HashMap::new(),
            next_type_var: 0,
            type_subst: HashMap::new(),
            current_line: 1,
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
            ShahinType::Array(inner) => ShahinType::Array(Box::new(self.resolve_type(*inner))),
            ShahinType::Pointer(inner) => ShahinType::Pointer(Box::new(self.resolve_type(*inner))),
            ShahinType::Function(params, ret) => {
                let r_params = params.into_iter().map(|p| self.resolve_type(p)).collect();
                let r_ret = Box::new(self.resolve_type(*ret));
                ShahinType::Function(r_params, r_ret)
            }
            _ => ty,
        }
    }

    fn unify(&mut self, t1: ShahinType, t2: ShahinType, span: Option<Span>) -> bool {
        let t1 = self.resolve_type(t1);
        let t2 = self.resolve_type(t2);

        if t1 == t2 {
            return true;
        }

        match (t1.clone(), t2.clone()) {
            (ShahinType::TypeVar(id), other) | (other, ShahinType::TypeVar(id)) => {
                // To do: Occurs check
                self.type_subst.insert(id, other);
                true
            }
            (ShahinType::Array(i1), ShahinType::Array(i2)) => {
                self.unify(*i1, *i2, span)
            }
            (ShahinType::Pointer(i1), ShahinType::Pointer(i2)) => {
                self.unify(*i1, *i2, span)
            }
            (ShahinType::Function(p1, r1), ShahinType::Function(p2, r2)) => {
                if p1.len() != p2.len() {
                    return false;
                }
                for (a, b) in p1.into_iter().zip(p2.into_iter()) {
                    if !self.unify(a, b, span) {
                        return false;
                    }
                }
                self.unify(*r1, *r2, span)
            }
            (ShahinType::Unknown, _) | (_, ShahinType::Unknown) => true,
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

    fn string_to_type(&self, name: &str) -> ShahinType {
        match name {
            "عدد" | "رقم" | "int" => ShahinType::Number,
            "عدد32" | "int32" | "i32" => ShahinType::Int32,
            "عدد64" | "int64" | "i64" => ShahinType::Int64,
            "عشري" | "float" => ShahinType::Float,
            "عشري32" | "float32" | "f32" => ShahinType::Float32,
            "عشري64" | "float64" | "f64" => ShahinType::Float64,
            "منطقي" | "بوليان" | "bool" => ShahinType::Boolean,
            "نص" | "string" => ShahinType::Str,
            "فارغ" | "void" => ShahinType::Void,
            _ => {
                if self.structs.contains_key(name) {
                    let fields = self.structs.get(name).unwrap().clone();
                    ShahinType::Struct(name.to_string(), fields)
                } else if self.enums.contains_key(name) {
                    let variants = self.enums.get(name).unwrap().clone();
                    ShahinType::Enum(name.to_string(), variants)
                } else {
                    ShahinType::Unknown
                }
            }
        }
    }

    pub fn errors(&self) -> &[SemanticError] {
        &self.errors
    }

    /// Get errors as Vec<String> for compatibility
    pub fn get_errors_string(&self) -> Vec<String> {
        self.errors.iter().map(|e| e.to_string()).collect()
    }

    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    fn add_error(&mut self, message: String, span: Option<Span>, error_type: SemanticErrorType) {
        // If no span is provided, use the current_line as fallback
        let span = span.or_else(|| {
            Some(Span {
                start: Position { line: self.current_line, column: 1 },
                end: Position { line: self.current_line, column: 1 },
            })
        });
        self.errors.push(SemanticError { message, span, error_type });
    }

    fn current_scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().unwrap()
    }

    fn push_scope(&mut self) {
        let parent = Box::new(self.scopes.last().unwrap().clone());
        self.scopes.push(Scope::new_child(parent));
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    // تحليل البرنامج الكامل
    pub fn analyze(&mut self, program: &Program) {
        println!("🔍 بدء التحليل الدلالي (على AST)...");
        
        // Initialize line counter to 0 (will be incremented before first statement analysis)
        self.current_line = 0;
        
        for stmt in &program.statements {
            // Increment line counter BEFORE analyzing each statement
            // Note: This is an approximation; actual line tracking requires AST span info
            self.current_line += 1;
            self.analyze_statement(stmt.as_ref());
        }

        if self.errors.is_empty() {
            println!("✅ التحليل الدلالي ناجح!");
        } else {
            println!("❌ تم العثور على {} أخطاء:", self.errors.len());
            for error in &self.errors {
                println!("  - {}", error);
            }
        }
    }

    fn analyze_statement(&mut self, stmt: &dyn Statement) {
        let any = stmt.as_any();
        
        if let Some(var_stmt) = any.downcast_ref::<VarStatement>() {
            self.analyze_var_statement(var_stmt);
        } else if let Some(expr_stmt) = any.downcast_ref::<ExpressionStatement>() {
            self.analyze_expression_statement(expr_stmt);
        } else if let Some(block) = any.downcast_ref::<BlockStatement>() {
            self.push_scope();
            for s in &block.statements {
                self.analyze_statement(s.as_ref());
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
        } else if let Some(unsafe_block) = any.downcast_ref::<UnsafeBlockStatement>() {
            self.analyze_unsafe_block(unsafe_block);
        } else if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
            self.analyze_struct_statement(struct_stmt);
        } else if let Some(enum_stmt) = any.downcast_ref::<EnumStatement>() {
            self.analyze_enum_statement(enum_stmt);
        } else if let Some(impl_stmt) = any.downcast_ref::<ImplStatement>() {
            self.analyze_impl_statement(impl_stmt);
        } else if let Some(method_call) = any.downcast_ref::<MethodCall>() {
            self.analyze_method_call(method_call);
        } else if let Some(import_stmt) = any.downcast_ref::<ImportStatement>() {
            self.analyze_import_statement(import_stmt);
        }
    }

    fn analyze_import_statement(&mut self, stmt: &ImportStatement) {
        let path = &stmt.path.value;
        println!("  ✓ استيراد مكتبة: {}", path);
        
        // TODO: In a real implementation, we would:
        // 1. Resolve the path to a file
        // 2. Parse that file into a Program
        // 3. Create a NEW SemanticAnalyzer for that program
        // 4. Extract public symbols and add them to the current scope
        
        // For now, we'll log it as successful parsing of the statement
    }

    fn analyze_cast_expression(&mut self, expr: &CastExpression) -> ShahinType {
        let left_type = self.analyze_expression(expr.expression.as_ref());
        let target_type = self.string_to_type(&expr.target_type.value);

        if target_type == ShahinType::Unknown {
            self.add_error(
                format!("نوع مجهول للتحويل إليه: '{}'", expr.target_type.value),
                None, // Span could be improved
                SemanticErrorType::TypeMismatch,
            );
            return ShahinType::Unknown;
        }

        // Basic safety check for safe casts
        if !expr.is_unsafe {
            // Potential checks: 
            // - numeric to numeric is usually okay
            // - pointer to same level pointer is okay
            // - int to pointer should be UNSAFE
            let resolved_left = self.resolve_type(left_type.clone());
            let resolved_target = self.resolve_type(target_type.clone());

            match (resolved_left, resolved_target) {
                (ShahinType::Number, ShahinType::Str) => {
                    // Allowed in some languages, but maybe we want it to be a function call?
                    // Let's allow it for now as a "safe" cast if it's a known conversion.
                },
                (ShahinType::Int64, ShahinType::Pointer(_)) | (ShahinType::Number, ShahinType::Pointer(_)) => {
                    self.add_error(
                        "تحويل العدد إلى مؤشر يجب أن يكون باستخدام 'كـ_غير_آمن'".to_string(),
                        None,
                        SemanticErrorType::InvalidOperation,
                    );
                },
                _ => {}
            }
        }

        target_type
    }

    fn analyze_impl_statement(&mut self, stmt: &ImplStatement) {
        let struct_name = &stmt.struct_name.value;
        
        println!("  ✓ تعريف تنفيذmethods لهيكل: {}", struct_name);
        
        // Verify the struct exists
        if let Some(ShahinType::Struct(name, fields)) = self.current_scope().get(struct_name) {
            println!("    - الهيكل {} موجود مع الحقول: {:?}", name, fields);
            
            // Register methods in the current scope
            let mut methods_map = HashMap::new();
            
            for method in &stmt.methods {
                // Extract method name from the boxed statement
                if let Some(func_stmt) = method.as_any().downcast_ref::<FunctionStatement>() {
                    let method_name = &func_stmt.name.value;
                    println!("    - طريقة: {}", method_name);
                    
                    // Create function type for the method
                    let param_types: Vec<ShahinType> = func_stmt.parameters.iter()
                        .map(|_| ShahinType::Unknown)
                        .collect();
                    
                    methods_map.insert(method_name.clone(), (param_types, ShahinType::Unknown));
                    
                    // Register the method (namespaced with struct name)
                    let _ = self.current_scope().define(
                        format!("{}#{}", struct_name, method_name),
                        ShahinType::Function(vec![], Box::new(ShahinType::Unknown))
                    );
                }
            }
            self.struct_methods.insert(struct_name.clone(), methods_map);
        } else {
            self.add_error(
                format!("الهيكل '{}' غير معرّف", struct_name),
                None,
                SemanticErrorType::UndefinedVariable,
            );
        }
    }

    fn analyze_struct_statement(&mut self, stmt: &StructStatement) {
        let struct_name = stmt.name.value.clone();
        let mut fields = Vec::new();
        
        for field in &stmt.fields {
            let field_name = field.name.value.clone();
            let field_type = self.string_to_type(&field.field_type.value);
            fields.push((field_name, field_type));
        }
        
        println!("  ✓ تعريف هيكل: {} مع الحقول المستخرجة", struct_name);
        
        // Register the struct type
        let _ = self.current_scope().define(struct_name.clone(), ShahinType::Struct(struct_name.clone(), fields.clone()));
        self.structs.insert(struct_name, fields);
    }

    fn analyze_enum_statement(&mut self, stmt: &EnumStatement) {
        let enum_name = stmt.name.value.clone();
        let variants: Vec<String> = stmt.variants.iter().map(|v| v.name.value.clone()).collect();
        
        println!("  ✓ تعريف نوع: {} مع المتغيرات: {:?}", enum_name, variants);
        
        // Register the enum type
        let _ = self.current_scope().define(enum_name.clone(), ShahinType::Enum(enum_name.clone(), variants.clone()));
        self.enums.insert(enum_name, variants);
    }

    fn analyze_var_statement(&mut self, stmt: &VarStatement) {
        let var_name = stmt.name.value.clone();
        
        // Resolve explicit type if provided
        let explicit_type = stmt.var_type.as_ref().map(|t| self.string_to_type(&t.value));
        
        // Infer type from value
        let inferred_type = if let Some(value) = &stmt.value {
            self.analyze_expression(value.as_ref())
        } else {
            self.new_type_var()
        };

        // Determine final type
        let var_type = if let Some(explicit) = explicit_type {
            if !self.unify(explicit.clone(), inferred_type.clone(), None) {
                self.add_error(
                    format!("نوع المتغير المذكور '{}' لا يتطابق مع نوع القيمة المسندة '{}'", explicit, inferred_type),
                    None,
                    SemanticErrorType::TypeMismatch,
                );
            }
            explicit
        } else {
            inferred_type
        };

        println!("  ✓ تعريف متغير: {} : {}", var_name, self.resolve_type(var_type.clone()));

        if let Err(e) = self.current_scope().define(var_name, var_type.clone()) {
            self.add_error(e, None, SemanticErrorType::AlreadyDefined);
        }
    }

    fn analyze_expression_statement(&mut self, stmt: &ExpressionStatement) {
        if let Some(expr) = &stmt.expression {
            self.analyze_expression(expr.as_ref());
        }
    }

    fn analyze_return_statement(&mut self, stmt: &ReturnStatement) {
        let return_type = if let Some(value) = &stmt.return_value {
            if let Some(ident) = value.as_any().downcast_ref::<Identifier>() {
                if self.current_scope().contains(&ident.value) {
                    println!("    ⚠️ تحليل الهروب: المتغير '{}' يهرب من النطاق (Escapes)", ident.value);
                    self.current_scope().set_escape_status(&ident.value, EscapeStatus::Escapes);
                }
            }
            self.analyze_expression(value.as_ref())
        } else {
            ShahinType::Void
        };

        println!("    → إرجاع: {}", return_type);
        
        // Check return type matches function
        if let Some(expected) = &self.current_function_return {
            let expected_inner = (*expected).clone();
            
            if !self.unify(expected_inner.clone(), return_type.clone(), None) {
                let resolved_ret = self.resolve_type(return_type);
                let resolved_expected = self.resolve_type(expected_inner);
                self.add_error(
                    format!("نوع الإرجاع '{}' لا يتطابق مع نوع الدالة المذكور '{}'", 
                        resolved_ret, resolved_expected),
                    None,
                    SemanticErrorType::TypeMismatch,
                );
            }
        }
    }

    fn analyze_print_statement(&mut self, stmt: &PrintStatement) {
        self.analyze_expression(stmt.expression.as_ref());
    }

    fn analyze_input_statement(&mut self, stmt: &InputStatement) {
        let var_name = stmt.variable.value.clone();
        if self.current_scope().get(&var_name).is_none() {
            self.add_error(
                format!("المتغير '{}' غير معرّف للإدخال", var_name),
                None,
                SemanticErrorType::UndefinedVariable,
            );
        }
    }

    fn analyze_function_statement(&mut self, stmt: &FunctionStatement) {
        let func_name = stmt.name.value.clone();
        
        // Define function type with parameters and return type
        let param_types: Vec<ShahinType> = stmt.parameters.iter()
            .map(|p| {
                if let Some(ty_ident) = &p.param_type {
                    self.string_to_type(&ty_ident.value)
                } else {
                    self.new_type_var()
                }
            })
            .collect();

        let ret_type = if let Some(ret_ident) = &stmt.return_type {
            self.string_to_type(&ret_ident.value)
        } else {
            self.new_type_var()
        };
        
        let func_type = ShahinType::Function(param_types.clone(), Box::new(ret_type.clone()));
        
        // Add to defined functions for later validation
        self.defined_functions.insert(func_name.clone(), (param_types.clone(), ret_type.clone()));

        // Check if already defined
        if self.current_scope().contains(&func_name) {
            self.add_error(
                format!("الدالة '{}' معرّفة مسبقاً", func_name),
                None,
                SemanticErrorType::AlreadyDefined,
            );
            return;
        }

        // Define in current scope
        if let Err(e) = self.current_scope().define(func_name.clone(), func_type.clone()) {
            self.add_error(e, None, SemanticErrorType::AlreadyDefined);
            return;
        }

        println!("  ✓ تعريف دالة: {} : {}", func_name, func_type);

        // Keep track of expected return type for return statements
        let old_return = self.current_function_return.clone();
        let old_async = self.in_async;
        self.current_function_return = Some(ret_type);
        self.in_async = stmt.is_async;

        // Create new scope for function body
        self.push_scope();
        
        // Add parameters to scope
        for (i, param) in stmt.parameters.iter().enumerate() {
            let p_type = param_types[i].clone();
            let _ = self.current_scope().define(param.name.value.clone(), p_type);
        }

        // Analyze function body
        self.analyze_block_statement(&stmt.body);
        
        self.pop_scope();
        self.current_function_return = old_return;
        self.in_async = old_async;
    }

    fn analyze_extern_statement(&mut self, stmt: &ExternStatement) {
        let func_name = stmt.name.value.clone();
        
        let param_types: Vec<ShahinType> = stmt.parameter_types.iter()
            .map(|id| self.string_to_type(&id.value))
            .collect();
        
        let ret_type = if let Some(ref rt) = stmt.return_type {
            self.string_to_type(&rt.value)
        } else {
            ShahinType::Void
        };
        
        let func_type = ShahinType::Function(param_types, Box::new(ret_type));
        let func_type_str = format!("{}", func_type);  // Clone for printing
        
        if let Err(e) = self.current_scope().define(func_name.clone(), func_type) {
            self.add_error(e, None, SemanticErrorType::AlreadyDefined);
        }
        
        println!("  ✓ تعريف دالة خارجية: {} ({})", func_name, func_type_str);
    }

    fn analyze_for_statement(&mut self, stmt: &ForStatement) {
        let var_name = stmt.variable.value.clone();
        
        // Analyze start and end expressions
        self.analyze_expression(stmt.start.as_ref());
        self.analyze_expression(stmt.end.as_ref());

        self.push_scope();
        let _ = self.current_scope().define(var_name, ShahinType::Number);
        
        self.analyze_block_statement(&stmt.body);
        
        self.pop_scope();
    }

    fn analyze_unsafe_block(&mut self, stmt: &UnsafeBlockStatement) {
        self.analyze_block_statement(&stmt.body);
    }

    fn analyze_block_statement(&mut self, block: &BlockStatement) {
        for stmt in &block.statements {
            self.analyze_statement(stmt.as_ref());
        }
    }

    fn analyze_expression(&mut self, expr: &dyn Expression) -> ShahinType {
        let any = expr.as_any();

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            let var_name = &ident.value;
            
            // Special case: wildcard '_' is always allowed (e.g. in match patterns)
            if var_name == "_" {
                return ShahinType::Unknown; // Wildcard matches anything
            }

            // Check ownership
            if self.current_scope().is_moved(var_name) {
                self.add_error(
                    format!("خطأ ملكية: استخدام متغير منقول (Moved Value) '{}'", var_name),
                    None,
                    SemanticErrorType::OwnershipError,
                );
            }
            
            if let Some(var_type) = self.current_scope().get(var_name) {
                println!("    ✓ استخدام: {} : {}", var_name, self.resolve_type(var_type.clone()));
                return var_type;
            } else {
                self.add_error(
                    format!("المتغير '{}' غير معرّف", var_name),
                    None,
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

        if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            return self.analyze_while_expression(while_expr);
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

        if let Some(try_catch) = any.downcast_ref::<TryCatchExpression>() {
            return self.analyze_try_catch_expression(try_catch);
        }

        if let Some(throw) = any.downcast_ref::<ThrowExpression>() {
            return self.analyze_throw_expression(throw);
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

        if let Some(func) = any.downcast_ref::<FunctionLiteral>() {
            return self.analyze_function_literal(func);
        }

        ShahinType::Unknown
    }

    fn analyze_infix_expression(&mut self, expr: &InfixExpression) -> ShahinType {
        let left_type = self.analyze_expression(expr.left.as_ref());
        let right_type = self.analyze_expression(expr.right.as_ref());

        let operator = &expr.operator;
        
        // Assignment
        if operator == "=" {
            // Check move semantics
            let resolved_right = self.resolve_type(right_type.clone());
            if !resolved_right.is_primitive() {
                if let Some(right_ident) = expr.right.as_any().downcast_ref::<Identifier>() {
                    println!("    📦 نقل ملكية المتغير '{}'", right_ident.value);
                    self.current_scope().mark_moved(&right_ident.value);
                }
            }

            if let Some(_ident) = expr.left.as_any().downcast_ref::<Identifier>() {
                if !self.unify(left_type.clone(), right_type.clone(), None) {
                    self.add_error(
                        format!("لا يمكن إسناد قيمة من نوع '{}' إلى متغير من نوع '{}'", right_type, left_type),
                        None,
                        SemanticErrorType::TypeMismatch,
                    );
                }
            }
            return right_type;
        }

        // Logical operators
        if operator == "و" || operator == "أو" {
            if left_type != ShahinType::Boolean || right_type != ShahinType::Boolean {
                self.add_error(
                    format!("العملية المنطقية '{}' تتطلب قيمتين منطقيتين", operator),
                    None,
                    SemanticErrorType::TypeMismatch,
                );
            }
            return ShahinType::Boolean;
        }

        // Comparison operators
        if ["==", "!=", "<", ">", "<=", ">="].contains(&operator.as_str()) {
            self.unify(left_type.clone(), right_type.clone(), None);
            return ShahinType::Boolean;
        }

        // Arithmetic and Bitwise operators
    if ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"].contains(&operator.as_str()) {
        // Unify operands for type inference
        self.unify(left_type.clone(), right_type.clone(), None);
            
            let l = self.resolve_type(left_type);
            let r = self.resolve_type(right_type);

            // String concatenation
            if operator == "+" && (l == ShahinType::Str || r == ShahinType::Str) {
                return ShahinType::Str;
            }
            
            // Float result if either operand is float
            if l == ShahinType::Float || r == ShahinType::Float {
                return ShahinType::Float;
            }
            
            return ShahinType::Number;
        }

        ShahinType::Unknown
    }

    fn analyze_prefix_expression(&mut self, expr: &PrefixExpression) -> ShahinType {
        let right_type = self.analyze_expression(expr.right.as_ref());
        
        if expr.operator == "ليس" || expr.operator == "!" {
            if right_type != ShahinType::Boolean {
                self.add_error(
                    format!("عامل 'ليس' يتطلب قيمة منطقية، لكنه получил {}", right_type),
                    None,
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

        right_type
    }

    fn analyze_call_expression(&mut self, expr: &CallExpression) -> ShahinType {
        let func_name = expr.function.string();
        
        // Analyze arguments once and store their types
        let mut arg_types = Vec::new();
        for arg in &expr.arguments {
            let arg_type = self.analyze_expression(arg.as_ref());
            arg_types.push(arg_type);
        }

        // Handle moves separately to avoid double analysis
        for (i, arg) in expr.arguments.iter().enumerate() {
            let resolved_arg = self.resolve_type(arg_types[i].clone());
            
            // Ownership: pass by value moves non-primitive types
            if !resolved_arg.is_primitive() {
                if let Some(ident) = arg.as_any().downcast_ref::<Identifier>() {
                    println!("    📦 تمرير ونقل ملكية المتغير '{}' كمعامل للدالة", ident.value);
                    self.current_scope().mark_moved(&ident.value);
                }
            }
        }

        // Check if function is defined
        if let Some(func_type) = self.current_scope().get(&func_name) {
            if let ShahinType::Function(params, ret) = func_type {
                for (i, arg_type) in arg_types.iter().enumerate() {
                    if i >= params.len() { 
                        self.add_error(
                            format!("الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}", 
                                func_name, params.len(), arg_types.len()),
                            None,
                            SemanticErrorType::InvalidArgument,
                        );
                        break; 
                    }
                    let param_type = params[i].clone();
                    
                    if !self.unify(param_type.clone(), arg_type.clone(), None) {
                        let resolved_param = self.resolve_type(param_type);
                        let resolved_arg = self.resolve_type(arg_type.clone());
                        self.add_error(
                            format!("المعامل {} للدالة '{}' يتوقع نوع '{}'، لكن تم تمرير '{}'", 
                                i + 1, func_name, resolved_param, resolved_arg),
                            None,
                            SemanticErrorType::TypeMismatch,
                        );
                    }
                }
                return *ret;
            }
        }

        // Built-in function return types
        match func_name.as_str() {
            "اطبع" | "ادخل" | "اضف" | "احذف" => ShahinType::Void,
            "انشئ_قائمة" => ShahinType::Array(Box::new(ShahinType::Number)),
            "حجم" | "طول_النص" => ShahinType::Number,
            "جيب" | "جيب_تمام" | "ظل" | "جذر" | "أس" => ShahinType::Float,
            _ => ShahinType::Unknown,
        }
    }

    fn analyze_if_expression(&mut self, expr: &IfExpression) -> ShahinType {
        let cond_type = self.analyze_expression(expr.condition.as_ref());
        
        if cond_type != ShahinType::Boolean {
            self.add_error(
                format!("شرط 'اذا' يجب أن يكون منطقي، لكنه {}", cond_type),
                None,
                SemanticErrorType::TypeMismatch,
            );
        }

        self.push_scope();
        self.analyze_block_statement(&expr.consequence);
        self.pop_scope();

        if let Some(alt) = &expr.alternative {
            self.push_scope();
            self.analyze_statement(alt.as_ref());
            self.pop_scope();
        }

        ShahinType::Void
    }

    fn analyze_while_expression(&mut self, expr: &WhileExpression) -> ShahinType {
        let cond_type = self.analyze_expression(expr.condition.as_ref());
        
        if cond_type != ShahinType::Boolean {
            self.add_error(
                format!("شرط 'بينما' يجب أن يكون منطقي، لكنه {}", cond_type),
                None,
                SemanticErrorType::TypeMismatch,
            );
        }

        self.in_loop = true;
        self.push_scope();
        self.analyze_block_statement(&expr.body);
        self.pop_scope();
        self.in_loop = false;

        ShahinType::Void
    }

    fn analyze_repeat_expression(&mut self, expr: &RepeatExpression) -> ShahinType {
        self.analyze_expression(expr.count.as_ref());

        self.in_loop = true;
        self.push_scope();
        self.analyze_block_statement(&expr.body);
        self.pop_scope();
        self.in_loop = false;

        ShahinType::Void
    }

    fn analyze_array_literal(&mut self, expr: &ArrayLiteral) -> ShahinType {
        if expr.elements.is_empty() {
            return ShahinType::Array(Box::new(ShahinType::Unknown));
        }

        let element_type = self.analyze_expression(expr.elements[0].as_ref());
        
        for (i, elem) in expr.elements.iter().enumerate().skip(1) {
            let elem_type = self.analyze_expression(elem.as_ref());
            if elem_type != element_type {
                self.add_error(
                    format!("عناصر المصفوفة يجب أن تكون من نفس النوع،found {} at index {}", elem_type, i),
                    None,
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        ShahinType::Array(Box::new(element_type))
    }

    fn analyze_index_expression(&mut self, expr: &IndexExpression) -> ShahinType {
        let left_type = self.analyze_expression(expr.left.as_ref());
        let index_type = self.analyze_expression(expr.index.as_ref());

        if index_type != ShahinType::Number {
            self.add_error(
                format!("فهرس المصفوفة يجب أن يكون رقم، لكنه {}", index_type),
                None,
                SemanticErrorType::TypeMismatch,
            );
        }

        if let ShahinType::Array(element_type) = left_type {
            return *element_type;
        }

        self.add_error(
            format!("لا يمكن الفهرسة على النوع {}", left_type),
            None,
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }

    fn analyze_slice_expression(&mut self, expr: &SliceExpression) -> ShahinType {
        let array_type = self.analyze_expression(expr.array.as_ref());

        // Check start index type if present
        if let Some(start) = &expr.start {
            let start_type = self.analyze_expression(start.as_ref());
            if start_type != ShahinType::Number {
                self.add_error(
                    format!("بداية الـslice يجب أن تكون رقم، لكن {}", start_type),
                    None,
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
                    None,
                    SemanticErrorType::TypeMismatch,
                );
            }
        }

        // Slices return arrays of the same element type
        if let ShahinType::Array(element_type) = array_type {
            println!("    ✓ عملية slice على مصفوفة");
            return ShahinType::Array(element_type);
        }

        self.add_error(
            format!("لا يمكن تطبيق slice على النوع {}", array_type),
            None,
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }

    fn analyze_field_access(&mut self, expr: &FieldAccess) -> ShahinType {
        let object_type = self.analyze_expression(expr.object.as_ref());
        let resolved_object = self.resolve_type(object_type.clone());
        let field_name = &expr.field.value;

        // Struct field access
        if let ShahinType::Struct(struct_name, fields) = &resolved_object {
            if let Some((_, field_type)) = fields.iter().find(|(n, _)| n == field_name) {
                println!("    ✓ الوصول للحقل: {}.{} -> {}", struct_name, field_name, field_type);
                return field_type.clone();
            } else {
                self.add_error(
                    format!("الحقل '{}' غير موجود في الهيكل '{}'", field_name, struct_name),
                    None,
                    SemanticErrorType::UndefinedVariable,
                );
                return ShahinType::Unknown;
            }
        }

        // Type inference for unannotated parameters (TypeVar)
        if let ShahinType::TypeVar(id) = resolved_object {
            // Find which struct has this field
            let mut matches = Vec::new();
            for (s_name, s_fields) in &self.structs {
                if s_fields.iter().any(|(f, _)| f == field_name) {
                    matches.push((s_name.clone(), s_fields.clone()));
                }
            }

            if matches.len() == 1 {
                let (s_name, s_fields) = matches[0].clone();
                let s_type = ShahinType::Struct(s_name.clone(), s_fields.clone());
                println!("    🔍 استدلال النوع للمتغير: ?T{} هو هيكل '{}' لوجود الحقل '{}'", id, s_name, field_name);
                self.unify(ShahinType::TypeVar(id), s_type, None);
                
                // Return the field type
                if let Some((_, f_type)) = s_fields.iter().find(|(n, _)| n == field_name) {
                    return f_type.clone();
                }
            } else if matches.len() > 1 {
                println!("    ⚠️ الغموض في استدلال النوع: الحقل '{}' موجود في عدة هياكل", field_name);
            }
        }

        // Enum variant access (Type.Variant)
        if let Some(ident) = expr.object.as_any().downcast_ref::<Identifier>() {
            let type_name = &ident.value;
            if let Some(enum_type) = self.current_scope().get(type_name) {
                if let ShahinType::Enum(e_name, variants) = enum_type {
                    if variants.contains(field_name) {
                        println!("    ✓ الوصول للمتغير: {}.{} -> نوع", e_name, field_name);
                        return ShahinType::EnumVariant(e_name, field_name.clone());
                    }
                }
            }
        }

        self.add_error(
            format!("لا يمكن الوصول لحقل '{}' على النوع {}", field_name, resolved_object),
            None,
            SemanticErrorType::InvalidOperation,
        );

        ShahinType::Unknown
    }



    fn analyze_struct_literal(&mut self, expr: &StructLiteral) -> ShahinType {
        let struct_type_name = &expr.struct_type.value;

        // Get the struct type from scope
        let (name, struct_fields) = if let Some(ShahinType::Struct(name, fields)) = self.current_scope().get(struct_type_name) {
            (name, fields.clone())
        } else {
            self.add_error(
                format!("النوع '{}' غير معرّف كهيكل", struct_type_name),
                None,
                SemanticErrorType::UndefinedVariable,
            );
            return ShahinType::Unknown;
        };

        // Validate all fields are provided and have correct types
        for field_value in &expr.fields {
            let field_name = &field_value.name.value;
            let _field_value_type = self.analyze_expression(field_value.value.as_ref());

            if let Some((_, expected_type)) = struct_fields.iter().find(|(n, _)| n == field_name) {
                // Type checking could be more strict here
                println!("    ✓ حقل الهيكل: {}: {}", field_name, expected_type);
            } else {
                self.add_error(
                    format!("الحقل '{}' غير موجود في هيكل '{}'", field_name, struct_type_name),
                    None,
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        ShahinType::Struct(name, struct_fields)
    }

    fn analyze_function_literal(&mut self, expr: &FunctionLiteral) -> ShahinType {
        let param_types: Vec<ShahinType> = expr.parameters.iter()
            .map(|_| ShahinType::Unknown)
            .collect();
        
        ShahinType::Function(param_types, Box::new(ShahinType::Unknown))
    }

    fn analyze_match_expression(&mut self, expr: &MatchExpression) -> ShahinType {
        // Analyze the expression being matched
        let _matched_type = self.analyze_expression(expr.expression.as_ref());
        
        println!("    ✓ تحليل تعبير طابق (match)");
        
        // Analyze all arms and collect their result types
        let mut result_type: Option<ShahinType> = None;
        let mut has_wildcard = false;
        
        for arm in &expr.arms {
            // Analyze the pattern
            let _pattern_type = self.analyze_expression(arm.pattern.as_ref());
            
            // Check if it's a wildcard pattern
            if let Some(ident) = arm.pattern.as_any().downcast_ref::<Identifier>() {
                if ident.value == "_" {
                    has_wildcard = true;
                }
            }
            
            // Analyze the consequence
            let arm_type = self.analyze_expression(arm.consequence.as_ref());
            
            // Ensure all arms return the same type
            if let Some(existing_type) = &result_type {
                if *existing_type != arm_type && arm_type != ShahinType::Unknown {
                    self.add_error(
                        "أنواع نتائج تعبير الطابق غير متسقة".to_string(),
                        None,
                        SemanticErrorType::TypeMismatch,
                    );
                }
            } else {
                result_type = Some(arm_type);
            }
        }
        
        if !has_wildcard {
            self.add_error(
                "تعبير الطابق يجب أن يحتوي على حالة wildcard (_)".to_string(),
                None,
                SemanticErrorType::InvalidOperation,
            );
        }
        
        result_type.unwrap_or(ShahinType::Unknown)
    }

    fn analyze_await_expression(&mut self, expr: &AwaitExpression) -> ShahinType {
        if !self.in_async {
            self.add_error(
                "لا يمكن استخدام 'انتظر' إلا داخل دالة 'تزامني'".to_string(),
                None,
                SemanticErrorType::InvalidOperation,
            );
        }
        
        println!("    ✓ تحليل تعبير انتظر (await)");
        
        // Analyze the value being awaited
        let awaited_type = self.analyze_expression(expr.value.as_ref());
        
        // In a real implementation, we would check if awaited_type is a Future/Task
        // and its inner type would be the result type.
        // For now, we'll just return the type itself.
        awaited_type
    }

    fn analyze_try_catch_expression(&mut self, expr: &TryCatchExpression) -> ShahinType {
        // Analyze the try block
        for stmt in &expr.try_block.statements {
            self.analyze_statement(stmt.as_ref());
        }
        
        // Add the catch variable to scope
        let catch_var_name = expr.catch_var.value.clone();
        if let Err(e) = self.current_scope().define(catch_var_name.clone(), ShahinType::Str) {
            self.add_error(e, None, SemanticErrorType::AlreadyDefined);
        }
        
        // Analyze the catch block
        for stmt in &expr.catch_block.statements {
            self.analyze_statement(stmt.as_ref());
        }
        
        println!("    ✓ تحليل تعبير جرب-التقط (try-catch)");
        
        // The result type is the type of the try block (or catch block if different)
        // For simplicity, we return Unknown
        ShahinType::Unknown
    }

    fn analyze_throw_expression(&mut self, expr: &ThrowExpression) -> ShahinType {
        // Analyze the value being thrown
        let _value_type = self.analyze_expression(expr.value.as_ref());
        
        println!("    ✓ تحليل تعبير رمّ (throw)");
        
        // Throw expression never returns normally, so we return Never type
        // For now, we use Unknown
        ShahinType::Unknown
    }

    fn analyze_method_call(&mut self, expr: &MethodCall) -> ShahinType {
        let object_type = self.analyze_expression(expr.object.as_ref());
        let method_name = &expr.method.value;

        if let ShahinType::Struct(struct_name, _) = &object_type {
            if let Some(methods) = self.struct_methods.get(struct_name) {
                if let Some((_params, _ret)) = methods.get(method_name) {
                    println!("    ✓ استدعاء طريقة: {}.{}", struct_name, method_name);
                    
                    // Validate arguments (simplified for now)
                    for arg in &expr.arguments {
                        self.analyze_expression(arg.as_ref());
                    }
                    
                    return ShahinType::Unknown; // Methods return Unknown for now
                } else {
                    self.add_error(
                        format!("الطريقة '{}' غير موجودة في الهيكل '{}'", method_name, struct_name),
                        None,
                        SemanticErrorType::UndefinedVariable,
                    );
                }
            } else {
                 self.add_error(
                    format!("الهيكل '{}' لا يحتوي على أي طرق (methods)", struct_name),
                    None,
                    SemanticErrorType::UndefinedVariable,
                );
            }
        }

        self.add_error(
            format!("لا يمكن استدعاء طريقة على النوع {}", object_type),
            None,
            SemanticErrorType::InvalidOperation,
        );
        ShahinType::Unknown
    }


}

// ==================== Tests ====================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scope_define_and_get() {
        let mut scope = Scope::new();
        scope.define("x".to_string(), ShahinType::Number).unwrap();
        
        assert_eq!(scope.get("x"), Some(ShahinType::Number));
    }

    #[test]
    fn test_scope_child_inheritance() {
        let mut parent = Scope::new();
        parent.define("x".to_string(), ShahinType::Number).unwrap();
        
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
            Box::new(ShahinType::Number)
        );
        assert_eq!(format!("{}", func_type), "دالة(عدد, عدد) -> عدد");
    }
}
