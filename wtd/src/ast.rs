use crate::token::Token;

// ==================== نظام تتبع الموقع في الكود المصدري ====================

/// يمثل موقعاً في الكود المصدري (سطر وعمود)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn new(line: usize, column: usize) -> Self {
        Self {
            start: Position { line, column },
            end: Position { line, column },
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

// ==================== Node Traits ====================

// العقدة الأساسية في شجرة النحو
pub trait Node {
    fn token_literal(&self) -> String;
    fn string(&self) -> String;
    fn as_any(&self) -> &dyn std::any::Any;
}

// أي جملة لا تعود بقيمة (مثل: متغير س = 5)
pub trait Statement: Node {
    fn statement_node(&self);
}

// أي تعبير يعود بقيمة (مثل: 5 + 5)
pub trait Expression: Node {
    fn expression_node(&self);
}

// البرنامج بأكمله عبارة عن قائمة من الجمل
pub struct Program {
    pub statements: Vec<Box<dyn Statement>>,
}

impl Node for Program {
    fn token_literal(&self) -> String {
        if self.statements.len() > 0 {
            self.statements[0].token_literal()
        } else {
            String::from("")
        }
    }

    fn string(&self) -> String {
        let mut out = String::new();
        for s in &self.statements {
            out.push_str(&s.string());
        }
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// جملة تعريف المتغير (مثال: متغير س: عدد = 5)
pub struct VarStatement {
    pub token: Token,
    pub name: Identifier,
    pub var_type: Option<Identifier>,
    pub value: Option<Box<dyn Expression>>,
}

impl Node for VarStatement {
    fn token_literal(&self) -> String {
        "متغير".to_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("متغير");
        out.push_str(" ");
        out.push_str(&self.name.string());
        
        if let Some(ty) = &self.var_type {
            out.push_str(": ");
            out.push_str(&ty.string());
        }
        
        out.push_str(" = ");

        if let Some(val) = &self.value {
            out.push_str(&val.string());
        }

        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for VarStatement {
    fn statement_node(&self) {}
}

// المعرفات (أسماء المتغيرات والدوال)
#[derive(Clone)]
pub struct Identifier {
    pub token: Token,
    pub value: String,
}

impl Node for Identifier {
    fn token_literal(&self) -> String {
        self.value.clone()
    }

    fn string(&self) -> String {
        self.value.clone()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for Identifier {
    fn expression_node(&self) {}
}

// الأرقام الصحيحة
#[derive(Clone)]
pub struct IntegerLiteral {
    pub token: Token,
    pub value: i64,
}

impl Node for IntegerLiteral {
    fn token_literal(&self) -> String {
        self.value.to_string()
    }

    fn string(&self) -> String {
        self.value.to_string()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for IntegerLiteral {
    fn expression_node(&self) {}
}

// الأرقام العشرية (مثل: 3.14)
pub struct FloatLiteral {
    pub token: Token,
    pub value: f64,
}

impl Node for FloatLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        self.token.clone().into_string()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for FloatLiteral {
    fn expression_node(&self) {}
}

// السلاسل النصية
#[derive(Clone)]
pub struct StringLiteral {
    pub token: Token,
    pub value: String,
}

impl Node for StringLiteral {
    fn token_literal(&self) -> String {
        self.value.clone()
    }

    fn string(&self) -> String {
        format!("\"{}\"", self.value)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for StringLiteral {
    fn expression_node(&self) {}
}

// القيم المنطقية
#[derive(Clone)]
pub struct BooleanLiteral {
    pub token: Token,
    pub value: bool,
}

impl Node for BooleanLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        self.token.clone().into_string()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for BooleanLiteral {
    fn expression_node(&self) {}
}

// تعبير له بادئة (مثل: -5 أو !صحيح)
pub struct PrefixExpression {
    pub token: Token,
    pub operator: String,
    pub right: Box<dyn Expression>,
}

impl Node for PrefixExpression {
    fn token_literal(&self) -> String {
        match &self.token {
            Token::Bang => "!".to_string(),
            Token::Minus => "-".to_string(),
            Token::Tilde => "~".to_string(),
            _ => "".to_string(),
        }
    }

    fn string(&self) -> String {
        format!("({}{})", self.operator, self.right.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for PrefixExpression {
    fn expression_node(&self) {}
}

// ==================== Cast Expression ====================
/// Cast expression - تحويل أنواع (مثال: س كـ نص)
/// Using `كـ` keyword for explicit type conversion
pub struct CastExpression {
    pub token: Token,      // The `كـ` token
    pub expression: Box<dyn Expression>,  // The value to cast
    pub target_type: Identifier,  // The target type
    pub is_unsafe: bool,   // Whether this is an unsafe cast (كـ_غير_آمن)
}

impl Node for CastExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        if self.is_unsafe {
            format!("({} كـ_غير_آمن {})", self.expression.string(), self.target_type.string())
        } else {
            format!("({} كـ {})", self.expression.string(), self.target_type.string())
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for CastExpression {
    fn expression_node(&self) {}
}

// تعبير متوسط (مثل: 5 + 5)
pub struct InfixExpression {
    pub token: Token,
    pub left: Box<dyn Expression>,
    pub operator: String,
    pub right: Box<dyn Expression>,
}

impl Node for InfixExpression {
    fn token_literal(&self) -> String {
        match &self.token {
            Token::Plus => "+".to_string(),
            Token::Minus => "-".to_string(),
            Token::Asterisk => "*".to_string(),
            Token::Slash => "/".to_string(),
            Token::Eq => "==".to_string(),
            Token::NotEq => "!=".to_string(),
            Token::Lt => "<".to_string(),
            Token::Gt => ">".to_string(),
            _ => "".to_string(),
        }
    }

    fn string(&self) -> String {
        format!("({} {} {})", self.left.string(), self.operator, self.right.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for InfixExpression {
    fn expression_node(&self) {}
}

// جملة التعبير (مثال: س + 5)
pub struct ExpressionStatement {
    pub token: Token,
    pub expression: Option<Box<dyn Expression>>,
}

impl Node for ExpressionStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        if let Some(expr) = &self.expression {
            expr.string()
        } else {
            String::from("")
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ExpressionStatement {
    fn statement_node(&self) {}
}

// كتلة من الجمل { }
pub struct BlockStatement {
    pub token: Token,
    pub statements: Vec<Box<dyn Statement>>,
}

impl Node for BlockStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        for s in &self.statements {
            out.push_str(&s.string());
        }
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for BlockStatement {
    fn statement_node(&self) {}
}

// التعبير الشرطي اذا/والا
pub struct IfExpression {
    pub token: Token,
    pub condition: Box<dyn Expression>,
    pub consequence: BlockStatement,
    pub alternative: Option<Box<dyn Statement>>,
}

impl Node for IfExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("اذا ");
        out.push_str(&self.condition.string());
        out.push_str(" { ");
        out.push_str(&self.consequence.string());
        out.push_str(" }");

        if let Some(alt) = &self.alternative {
            out.push_str(" والا ");
            out.push_str(&alt.string());
        }

        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for IfExpression {
    fn expression_node(&self) {}
}

// جملة الطباعة (مثال: اطبع(10))
pub struct PrintStatement {
    pub token: Token,
    pub expression: Box<dyn Expression>,
}

impl Node for PrintStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("اطبع({})", self.expression.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for PrintStatement {
    fn statement_node(&self) {}
}

// جملة الإدخال (مثال: ادخل(س))
pub struct InputStatement {
    pub token: Token,
    pub variable: Identifier,
}

impl Node for InputStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("ادخل({})", self.variable.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for InputStatement {
    fn statement_node(&self) {}
}

// تعريف دالة (مثل: دالة جمع(س: عدد, ص: عدد) كـ عدد { ... })
pub struct FunctionStatement {
    pub token: Token,
    pub name: Identifier,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
    pub is_inline: bool,
    pub is_public: bool,
    pub is_async: bool,
}

#[derive(Clone)]
pub struct FunctionParameter {
    pub name: Identifier,
    pub param_type: Option<Identifier>,
}

impl Node for FunctionStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let params: Vec<String> = self.parameters.iter().map(|p| {
            if let Some(ty) = &p.param_type {
                format!("{}: {}", p.name.string(), ty.string())
            } else {
                p.name.string()
            }
        }).collect();
        out.push_str(&self.token_literal());
        out.push_str(" ");
        out.push_str(&self.name.string());
        out.push_str("(");
        out.push_str(&params.join(", "));
        out.push_str(") ");
        if let Some(ret) = &self.return_type {
            out.push_str("كـ ");
            out.push_str(&ret.string());
            out.push_str(" ");
        }
        out.push_str(&self.body.string());
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for FunctionStatement {
    fn statement_node(&self) {}
}

// تعريف دالة خارجية (مثل: خارجي دالة جيب_تمام(رقم))
pub struct ExternStatement {
    pub token: Token,
    pub name: Identifier,
    pub parameters: Vec<Identifier>,
    pub parameter_types: Vec<Identifier>,
    pub return_type: Option<Identifier>,
    pub is_inline: bool,  // لتحفيز الـ Inlining
}

impl Node for ExternStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let params: Vec<String> = self.parameters.iter().enumerate().map(|(i, p)| {
            if i < self.parameter_types.len() {
                format!("{}: {}", p.string(), self.parameter_types[i].string())
            } else {
                p.string()
            }
        }).collect();
        out.push_str("خارجي ");
        out.push_str(&self.name.string());
        out.push_str("(");
        out.push_str(&params.join(", "));
        out.push_str(")");
        if let Some(ret) = &self.return_type {
            out.push_str(" -> ");
            out.push_str(&ret.string());
        }
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ExternStatement {
    fn statement_node(&self) {}
}

// دالة
pub struct FunctionLiteral {
    pub token: Token,
    pub parameters: Vec<Identifier>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
}

impl Node for FunctionLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let params: Vec<String> = self.parameters.iter().map(|p| p.string()).collect();
        out.push_str(&self.token_literal());
        out.push_str("(");
        out.push_str(&params.join(", "));
        out.push_str(") ");
        if let Some(ret) = &self.return_type {
            out.push_str("كـ ");
            out.push_str(&ret.string());
            out.push_str(" ");
        }
        out.push_str(&self.body.string());
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for FunctionLiteral {
    fn expression_node(&self) {}
}

// استدعاء دالة
pub struct CallExpression {
    pub token: Token,
    pub function: Box<dyn Expression>,
    pub arguments: Vec<Box<dyn Expression>>,
}

impl Node for CallExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let args: Vec<String> = self.arguments.iter().map(|a| a.string()).collect();
        out.push_str(&self.function.string());
        out.push_str("(");
        out.push_str(&args.join(", "));
        out.push_str(")");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for CallExpression {
    fn expression_node(&self) {}
}

// جملة إرجاع قيمة
pub struct ReturnStatement {
    pub token: Token,
    pub return_value: Option<Box<dyn Expression>>,
}

impl Node for ReturnStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.token_literal());
        out.push_str(" ");
        if let Some(val) = &self.return_value {
            out.push_str(&val.string());
        }
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ReturnStatement {
    fn statement_node(&self) {}
}

// كتلة غير آمنة
pub struct UnsafeBlockStatement {
    pub token: Token,
    pub body: BlockStatement,
}

impl Node for UnsafeBlockStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("غير_امن { ");
        out.push_str(&self.body.string());
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for UnsafeBlockStatement {
    fn statement_node(&self) {}
}

// تعبير المصفوفة (مثال: [1, 2, 3])
pub struct ArrayLiteral {
    pub token: Token,
    pub elements: Vec<Box<dyn Expression>>,
}

impl Node for ArrayLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let mut elements = Vec::new();
        for e in &self.elements {
            elements.push(e.string());
        }
        out.push_str("[");
        out.push_str(&elements.join(", "));
        out.push_str("]");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for ArrayLiteral {
    fn expression_node(&self) {}
}

// تعبير الفهرسة (مثال: قائمة[0])
pub struct IndexExpression {
    pub token: Token,
    pub left: Box<dyn Expression>,
    pub index: Box<dyn Expression>,
}

impl Node for IndexExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("({}[{}])", self.left.string(), self.index.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for IndexExpression {
    fn expression_node(&self) {}
}

// تعبير_slice (مثال: قائمة[1:3] أو قائمة[:3] أو قائمة[1:])
pub struct SliceExpression {
    pub token: Token,
    pub array: Box<dyn Expression>,
    pub start: Option<Box<dyn Expression>>,  // None means from beginning
    pub end: Option<Box<dyn Expression>>,    // None means to end
}

impl Node for SliceExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let start_str = self.start.as_ref()
            .map(|s| s.string())
            .unwrap_or_default();
        let end_str = self.end.as_ref()
            .map(|e| e.string())
            .unwrap_or_default();
        format!("({}[{}:{}])", self.array.string(), start_str, end_str)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for SliceExpression {
    fn expression_node(&self) {}
}

// جملة الدوران (لكل س من 1 الى 10)
pub struct ForStatement {
    pub token: Token, // 'لكل'
    pub variable: Identifier,
    pub start: Box<dyn Expression>,
    pub end: Box<dyn Expression>,
    pub body: BlockStatement,
}

impl Node for ForStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("لكل {} من {} الى {} {{ {} }}", 
            self.variable.string(), 
            self.start.string(), 
            self.end.string(), 
            self.body.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ForStatement {
    fn statement_node(&self) {}
}

// حلقة بينما
pub struct WhileExpression {
    pub token: Token,
    pub condition: Box<dyn Expression>,
    pub body: BlockStatement,
}

impl Node for WhileExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("بينما ");
        out.push_str(&self.condition.string());
        out.push_str(" { ");
        out.push_str(&self.body.string());
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for WhileExpression {
    fn expression_node(&self) {}
}

// حلقة كرر
pub struct RepeatExpression {
    pub token: Token,
    pub count: Box<dyn Expression>,
    pub body: BlockStatement,
}

impl Node for RepeatExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("كرر ");
        out.push_str(&self.count.string());
        out.push_str(" { ");
        out.push_str(&self.body.string());
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for RepeatExpression {
    fn expression_node(&self) {}
}

// ==================== Struct Support (Phase 3) ====================

/// تعريف هيكل (Struct)
/// مثال: هيكل شخص { اسم: نص, عمر: عدد }
pub struct StructStatement {
    pub token: Token,
    pub name: Identifier,
    pub fields: Vec<StructField>,
}

#[derive(Clone)]
pub struct StructField {
    pub name: Identifier,
    pub field_type: Identifier, // Type name like "نص" or "عدد"
}

impl Node for StructStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("هيكل ");
        out.push_str(&self.name.string());
        out.push_str(" { ");
        for field in &self.fields {
            out.push_str(&field.name.string());
            out.push_str(": ");
            out.push_str(&field.field_type.string());
            out.push_str(", ");
        }
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for StructStatement {
    fn statement_node(&self) {}
}

/// إنشاء هيكل (Struct Literal)
/// مثال: شخص { اسم: "أحمد", عمر: 25 }
pub struct StructLiteral {
    pub token: Token,
    pub struct_type: Identifier,
    pub fields: Vec<StructFieldValue>,
}

pub struct StructFieldValue {
    pub name: Identifier,
    pub value: Box<dyn Expression>,
}

impl Node for StructLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.struct_type.string());
        out.push_str(" { ");
        for field in &self.fields {
            out.push_str(&field.name.string());
            out.push_str(": ");
            out.push_str(&field.value.string());
            out.push_str(", ");
        }
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for StructLiteral {
    fn expression_node(&self) {}
}

/// الوصول لحقل في هيكل
/// مثال: ش.اسم
pub struct FieldAccess {
    pub token: Token,
    pub object: Box<dyn Expression>,
    pub field: Identifier,
}

impl Node for FieldAccess {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("{}.{}", self.object.string(), self.field.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for FieldAccess {
    fn expression_node(&self) {}
}

// ==================== Enum Support (Phase 3) ====================

/// تنفيذ دوال هيكل (Impl Block)
/// مثال: implements شخص { دالة طريقة1(س) { ... } دالة طريقة2() { ... } }
pub struct ImplStatement {
    pub token: Token,
    pub struct_name: Identifier,
    pub methods: Vec<Box<dyn Statement>>,  // Store as boxed statements
}

impl Node for ImplStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("implements ");
        out.push_str(&self.struct_name.string());
        out.push_str(" { ");
        for method in &self.methods {
            out.push_str(&method.string());
        }
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ImplStatement {
    fn statement_node(&self) {}
}

/// تعبير استدعاء الدالة (Method Call)
/// مثال: ش.طريقة1()
pub struct MethodCall {
    pub token: Token,
    pub object: Box<dyn Expression>,
    pub method: Identifier,
    pub arguments: Vec<Box<dyn Expression>>,
}

impl Node for MethodCall {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.object.string());
        out.push_str(".");
        out.push_str(&self.method.string());
        out.push_str("(");
        for (i, arg) in self.arguments.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&arg.string());
        }
        out.push_str(")");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for MethodCall {
    fn expression_node(&self) {}
}

// ==================== Enum Support (Phase 3) ====================

/// تعريف تعداد (Enum)
/// مثال: نوع اللون { احمر, اخضر, ازرق }
pub struct EnumStatement {
    pub token: Token,
    pub name: Identifier,
    pub variants: Vec<EnumVariant>,
}

#[derive(Clone)]
pub struct EnumVariant {
    pub name: Identifier,
    pub associated_type: Option<Identifier>, // For cases like Option<T>
}

impl Node for EnumStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("نوع ");
        out.push_str(&self.name.string());
        out.push_str(" { ");
        for variant in &self.variants {
            out.push_str(&variant.name.string());
            if let Some(ref t) = variant.associated_type {
                out.push_str("(");
                out.push_str(&t.string());
                out.push_str(")");
            }
            out.push_str(", ");
        }
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for EnumStatement {
    fn statement_node(&self) {}
}

/// استخدام متغير من التعداد
/// مثال: اللون.احمر
pub struct EnumVariantAccess {
    pub token: Token,
    pub enum_type: Identifier,
    pub variant: Identifier,
}

impl Node for EnumVariantAccess {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("{}.{}", self.enum_type.string(), self.variant.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for EnumVariantAccess {
    fn expression_node(&self) {}
}

/// Match expression for enum pattern matching
/// مثال: طابق (ن) { 1 => "أول", 2 => "ثاني", _ => "غير معروف" }
pub struct MatchExpression {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub arms: Vec<MatchArm>,
}

pub struct MatchArm {
    pub pattern: Box<dyn Expression>,
    pub consequence: Box<dyn Expression>,
}

impl Node for MatchExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("طابق ");
        out.push_str(&self.expression.string());
        out.push_str(" { ");
        for arm in &self.arms {
            out.push_str(&arm.pattern.string());
            out.push_str(" => ");
            out.push_str(&arm.consequence.string());
            out.push_str(", ");
        }
        out.push_str(" }");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for MatchExpression {
    fn expression_node(&self) {}
}

// ==================== Try-Catch Error Handling ====================

/// Try-Catch expression (مثال: جرب { ... } التقط(خطأ) { ... })
pub struct TryCatchExpression {
    pub token: Token,
    pub try_block: BlockStatement,
    pub catch_var: Identifier,      // Variable to hold the error
    pub catch_block: BlockStatement,
}

impl Node for TryCatchExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("جرب {} التقط({}) {}", 
            self.try_block.string(),
            self.catch_var.string(),
            self.catch_block.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for TryCatchExpression {
    fn expression_node(&self) {}
}

/// Throw expression (مثال: رمّ خطأ_ما)
pub struct ThrowExpression {
    pub token: Token,
    pub value: Box<dyn Expression>,
}

impl Node for ThrowExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("رمّ {}", self.value.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for ThrowExpression {
    fn expression_node(&self) {}
}

// ==================== Shaheen Enhancements ====================

/// تعريف صنف / اسم مستعار لنوع (Type Alias)
/// مثال: صنف رقم = عدد
pub struct TypeAliasStatement {
    pub token: Token,
    pub name: Identifier,
    pub underlying_type: Identifier,
    pub is_public: bool,
}

impl Node for TypeAliasStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        if self.is_public {
            out.push_str("عام ");
        }
        out.push_str("صنف ");
        out.push_str(&self.name.string());
        out.push_str(" = ");
        out.push_str(&self.underlying_type.string());
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for TypeAliasStatement {
    fn statement_node(&self) {}
}

/// تعريف صفة / واجهة (Trait)
/// مثال: صفة متحرك { دالة تحرك() }
pub struct TraitStatement {
    pub token: Token,
    pub name: Identifier,
    pub methods: Vec<TraitMethod>,
    pub is_public: bool,
}

pub struct TraitMethod {
    pub name: Identifier,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub is_async: bool,
}

impl Node for TraitStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        if self.is_public {
            out.push_str("عام ");
        }
        out.push_str("صفة ");
        out.push_str(&self.name.string());
        out.push_str(" { ");
        for method in &self.methods {
            if method.is_async {
                out.push_str("تزامني ");
            }
            out.push_str("دالة ");
            out.push_str(&method.name.string());
            out.push_str("(");
            let params: Vec<String> = method.parameters.iter().map(|p| {
                if let Some(ty) = &p.param_type {
                    format!("{}: {}", p.name.string(), ty.string())
                } else {
                    p.name.string()
                }
            }).collect();
            out.push_str(&params.join(", "));
            out.push_str(")");
            if let Some(ret) = &method.return_type {
                out.push_str(" كـ ");
                out.push_str(&ret.string());
            }
            out.push_str(" ");
        }
        out.push_str("}");
        out
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for TraitStatement {
    fn statement_node(&self) {}
}

// تعبير الانتظار (Await)
pub struct AwaitExpression {
    pub token: Token,
    pub value: Box<dyn Expression>,
}

impl Node for AwaitExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("انتظر {}", self.value.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for AwaitExpression {
    fn expression_node(&self) {}
}

/// تعبير الكتلة (Block Expression)
/// يسمح باستخدام الكتل { ... } كقيم في تعبيرات مثل أذرع المطابقة
pub struct BlockExpression {
    pub token: Token, // '{'
    pub block: BlockStatement,
}

impl Node for BlockExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        self.block.string()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for BlockExpression {
    fn expression_node(&self) {}
}

/// استيراد ملف (Import)
/// مثال: استورد "المكتبه"
pub struct ImportStatement {
    pub token: Token,
    pub path: StringLiteral,
}

impl Node for ImportStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("استورد {}", self.path.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ImportStatement {
    fn statement_node(&self) {}
}
