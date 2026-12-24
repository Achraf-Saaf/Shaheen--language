use crate::source_manager::SourceSpan;
use crate::token::Token;

// ==================== ???? ???? ?????? ?? ????? ??????? ====================

/// ???? ?????? ?? ????? ??????? (??? ?????)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

impl std::fmt::Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}-{}:{}",
            self.start.line, self.start.column, self.end.line, self.end.column
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

// ?????? ???????? ?? ???? ?????
pub trait Node {
    fn token_literal(&self) -> String;
    fn string(&self) -> String;
    fn as_any(&self) -> &dyn std::any::Any;
}

// ?? ???? ?? ???? ????? (???: ????? ? = 5)
pub trait Statement: Node {
    fn statement_node(&self);
    fn clone_box(&self) -> Box<dyn Statement>;
}

// ?? ????? ???? ????? (???: 5 + 5)
pub trait Expression: Node {
    fn expression_node(&self);
    fn clone_box(&self) -> Box<dyn Expression>;
}

impl Clone for Box<dyn Statement> {
    fn clone(&self) -> Self {
        (**self).clone_box()
    }
}

impl Clone for Box<dyn Expression> {
    fn clone(&self) -> Self {
        (**self).clone_box()
    }
}

// ???????? ?????? ????? ?? ????? ?? ?????
pub struct Program {
    pub statements: Vec<Box<dyn Statement>>,
    pub span: SourceSpan,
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

// ???? ????? ??????? (????: ????? ?: ??? = 5)
#[derive(Clone)]
pub struct VarStatement {
    pub token: Token,
    pub name: Identifier,
    pub var_type: Option<Identifier>,
    pub value: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
}

impl Node for VarStatement {
    fn token_literal(&self) -> String {
        "?????".to_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("?????");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ?????? ?????? (????: ????? ??? = ???)
#[derive(Clone)]
pub struct ConstStatement {
    pub token: Token,
    pub name: Identifier,
    pub const_type: Option<Identifier>,
    pub value: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
}

impl Node for ConstStatement {
    fn token_literal(&self) -> String {
        "?????".to_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("?????");
        out.push_str(" ");
        out.push_str(&self.name.string());

        if let Some(ty) = &self.const_type {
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

impl Statement for ConstStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ???????? (????? ????????? ???????)
#[derive(Debug, Clone)]
pub struct Identifier {
    pub token: Token,
    pub value: String,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ??????? ???????
#[derive(Clone)]
pub struct IntegerLiteral {
    pub token: Token,
    pub value: i64,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ??????? ??????? (???: 3.14)
#[derive(Clone)]
pub struct FloatLiteral {
    pub token: Token,
    pub value: f64,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ??????? ??????
#[derive(Clone)]
pub struct StringLiteral {
    pub token: Token,
    pub value: String,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ????? ????????
#[derive(Clone)]
pub struct BooleanLiteral {
    pub token: Token,
    pub value: bool,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ????? ?? ????? (???: -5 ?? !????)
#[derive(Clone)]
pub struct PrefixExpression {
    pub token: Token,
    pub operator: String,
    pub right: Box<dyn Expression>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Cast Expression ====================
/// Cast expression - ????? ????? (????: ? ?? ??)
/// Using `??` keyword for explicit type conversion
#[derive(Clone)]
pub struct CastExpression {
    pub token: Token,                    // The `??` token
    pub expression: Box<dyn Expression>, // The value to cast
    pub target_type: Identifier,         // The target type
    pub is_unsafe: bool,                 // Whether this is an unsafe cast (??_???_???)
    pub span: SourceSpan,
}

impl Node for CastExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        if self.is_unsafe {
            format!(
                "({} ??_???_??? {})",
                self.expression.string(),
                self.target_type.string()
            )
        } else {
            format!(
                "({} ?? {})",
                self.expression.string(),
                self.target_type.string()
            )
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for CastExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ????? ????? (???: 5 + 5)
#[derive(Clone)]
pub struct InfixExpression {
    pub token: Token,
    pub left: Box<dyn Expression>,
    pub operator: String,
    pub right: Box<dyn Expression>,
    pub span: SourceSpan,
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
        format!(
            "({} {} {})",
            self.left.string(),
            self.operator,
            self.right.string()
        )
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for InfixExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ???? ??????? (????: ? + 5)
#[derive(Clone)]
pub struct ExpressionStatement {
    pub token: Token,
    pub expression: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ???? ?? ????? { }
pub struct BlockStatement {
    pub token: Token,
    pub statements: Vec<Box<dyn Statement>>,
    pub span: SourceSpan,
}

impl Clone for BlockStatement {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            statements: self.statements.iter().map(|s| s.clone_box()).collect(),
            span: self.span,
        }
    }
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ??????? ?????? ???/????
#[derive(Clone)]
pub struct IfExpression {
    pub token: Token,
    pub condition: Box<dyn Expression>,
    pub consequence: BlockStatement,
    pub alternative: Option<Box<dyn Statement>>,
    pub span: SourceSpan,
}

impl Node for IfExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("??? ");
        out.push_str(&self.condition.string());
        out.push_str(" { ");
        out.push_str(&self.consequence.string());
        out.push_str(" }");

        if let Some(alt) = &self.alternative {
            out.push_str(" ???? ");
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ???? ??????? (????: ????(10))
#[derive(Clone)]
pub struct PrintStatement {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for PrintStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("????({})", self.expression.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for PrintStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ???? ??????? (????: ????(?))
#[derive(Clone)]
pub struct InputStatement {
    pub token: Token,
    pub variable: Identifier,
    pub span: SourceSpan,
}

impl Node for InputStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("????({})", self.variable.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for InputStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Type Parameter (Generics) ====================

/// Kind of a generic parameter in the legacy AST.
#[derive(Debug, Clone)]
pub enum TypeParameterKind {
    /// A type parameter (e.g., `T` in `<T: قابل_للطباعة>`)
    Type,
    /// A const parameter (e.g., `ثابت N` or `ثابت N: عدد`)
    Const { ty: Option<Identifier> },
}

#[derive(Debug, Clone)]
pub struct TypeParameter {
    pub name: Identifier,
    pub bounds: Vec<Identifier>,
    pub kind: TypeParameterKind,
}

#[derive(Clone)]
pub struct FunctionStatement {
    pub token: Token,
    pub name: Identifier,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
    pub type_params: Vec<TypeParameter>,
    pub where_clause: Option<WhereClause>,
    pub is_inline: bool,
    pub is_public: bool,
    pub is_async: bool,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct FunctionParameter {
    pub name: Identifier,
    pub param_type: Option<Identifier>,
    pub span: SourceSpan,
}

impl Node for FunctionStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let params: Vec<String> = self
            .parameters
            .iter()
            .map(|p| {
                if let Some(ty) = &p.param_type {
                    format!("{}: {}", p.name.string(), ty.string())
                } else {
                    p.name.string()
                }
            })
            .collect();
        out.push_str(&self.token_literal());
        out.push_str(" ");
        out.push_str(&self.name.string());
        out.push_str("(");
        out.push_str(&params.join(", "));
        out.push_str(") ");
        if let Some(ret) = &self.return_type {
            out.push_str("?? ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ????? ???? ?????? (???: ????? ???? ???_????(???))
#[derive(Clone)]
pub struct ExternStatement {
    pub token: Token,
    pub name: Identifier,
    pub parameters: Vec<Identifier>,
    pub parameter_types: Vec<Identifier>,
    pub return_type: Option<Identifier>,
    pub c_symbol: Option<String>,
    pub is_inline: bool, // ?????? ??? Inlining
    pub span: SourceSpan,
}

impl Node for ExternStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let params: Vec<String> = self
            .parameters
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i < self.parameter_types.len() {
                    format!("{}: {}", p.string(), self.parameter_types[i].string())
                } else {
                    p.string()
                }
            })
            .collect();
        out.push_str("????? ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ????
#[derive(Clone)]
pub struct FunctionLiteral {
    pub token: Token,
    pub parameters: Vec<Identifier>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
    pub span: SourceSpan,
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
            out.push_str("?? ");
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ??????? ????
#[derive(Clone)]
pub struct CallExpression {
    pub token: Token,
    pub function: Box<dyn Expression>,
    pub arguments: Vec<Box<dyn Expression>>,
    pub generic_args: Vec<String>,
    pub span: SourceSpan,
}

impl Node for CallExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        let args: Vec<String> = self.arguments.iter().map(|a| a.string()).collect();
        out.push_str(&self.function.string());
        if !self.generic_args.is_empty() {
            out.push_str("<");
            out.push_str(&self.generic_args.join(", "));
            out.push_str(">");
        }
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ???? ????? ????
#[derive(Clone)]
pub struct ReturnStatement {
    pub token: Token,
    pub return_value: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ???? ??? ????
#[derive(Clone)]
pub struct UnsafeBlockStatement {
    pub token: Token,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for UnsafeBlockStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("???_??? { ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ????? ???????? (????: [1, 2, 3])
#[derive(Clone)]
pub struct ArrayLiteral {
    pub token: Token,
    pub elements: Vec<Box<dyn Expression>>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ????? ??????? (????: ?????[0])
#[derive(Clone)]
pub struct IndexExpression {
    pub token: Token,
    pub left: Box<dyn Expression>,
    pub index: Box<dyn Expression>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ?????_slice (????: ?????[1:3] ?? ?????[:3] ?? ?????[1:])
#[derive(Clone)]
pub struct SliceExpression {
    pub token: Token,
    pub array: Box<dyn Expression>,
    pub start: Option<Box<dyn Expression>>, // None means from beginning
    pub end: Option<Box<dyn Expression>>,   // None means to end
    pub span: SourceSpan,
}

impl Node for SliceExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let start_str = self.start.as_ref().map(|s| s.string()).unwrap_or_default();
        let end_str = self.end.as_ref().map(|e| e.string()).unwrap_or_default();
        format!("({}[{}:{}])", self.array.string(), start_str, end_str)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for SliceExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ???? ??????? (??? ? ?? 1 ??? 10)
#[derive(Clone)]
pub struct ForStatement {
    pub token: Token, // '???'
    pub variable: Identifier,
    pub start: Box<dyn Expression>,
    pub end: Box<dyn Expression>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for ForStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!(
            "??? {} ?? {} ??? {} {{ {} }}",
            self.variable.string(),
            self.start.string(),
            self.end.string(),
            self.body.string()
        )
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ForStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ???? ?????
#[derive(Clone)]
pub struct WhileExpression {
    pub token: Token,
    pub condition: Box<dyn Expression>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for WhileExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("????? ");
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ???? ???
#[derive(Clone)]
pub struct RepeatExpression {
    pub token: Token,
    pub count: Box<dyn Expression>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for RepeatExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("??? ");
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Struct Support (Phase 3) ====================

/// ????? ???? (Struct)
/// ????: ???? ??? { ???: ??, ???: ??? }
#[derive(Clone)]
pub struct StructStatement {
    pub token: Token,
    pub name: Identifier,
    pub fields: Vec<StructField>,
    pub methods: Vec<Box<dyn Statement>>,
    pub type_params: Vec<TypeParameter>,
    pub is_public: bool,
    pub where_clause: Option<WhereClause>,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct StructField {
    pub name: Identifier,
    pub field_type: Identifier, // Type name like "??" or "???"
    pub span: SourceSpan,
}

impl Node for StructStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("???? ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

/// ????? ???? (Struct Literal)
/// ????: ??? { ???: "????", ???: 25 }
#[derive(Clone)]
pub struct StructLiteral {
    pub token: Token,
    pub struct_type: Identifier,
    pub fields: Vec<StructFieldValue>,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct StructFieldValue {
    pub name: Identifier,
    pub value: Box<dyn Expression>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

/// ?????? ???? ?? ????
/// ????: ?.???
#[derive(Clone)]
pub struct FieldAccess {
    pub token: Token,
    pub object: Box<dyn Expression>,
    pub field: Identifier,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Enum Support (Phase 3) ====================

/// ????? ???? ???? (Impl Block)
/// ????: implements ??? { ???? ?????1(?) { ... } ???? ?????2() { ... } }
#[derive(Clone)]
pub struct ImplStatement {
    pub token: Token,
    pub struct_name: Identifier,
    pub methods: Vec<Box<dyn Statement>>, // Store as boxed statements
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

/// ????? ??????? ?????? (Method Call)
/// ????: ?.?????1()
#[derive(Clone)]
pub struct MethodCall {
    pub token: Token,
    pub object: Box<dyn Expression>,
    pub method: Identifier,
    pub arguments: Vec<Box<dyn Expression>>,
    pub span: SourceSpan,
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Enum Support (Phase 3) ====================

/// ????? ????? (Enum)
/// ????: ??? ????? { ????, ????, ???? }
#[derive(Clone)]
pub struct EnumStatement {
    pub token: Token,
    pub name: Identifier,
    pub variants: Vec<EnumVariant>,
    pub type_params: Vec<TypeParameter>,
    pub is_public: bool,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct EnumVariant {
    pub name: Identifier,
    pub associated_type: Option<Identifier>, // For cases like Option<T>
    pub fields: Vec<StructField>,
    pub discriminant: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
}

impl Node for EnumStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("??? ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

/// ??????? ????? ?? ???????
/// ????: ?????.????
#[derive(Clone)]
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

/// Match expression for enum pattern matching
/// ????: ???? (?) { 1 => "???", 2 => "????", _ => "??? ?????" }
#[derive(Clone)]
pub struct MatchExpression {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub arms: Vec<MatchArm>,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub consequence: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for MatchExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("???? ");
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Try-Catch Error Handling ====================

/// Try-Catch expression (????: ??? { ... } ?????(???) { ... })
#[derive(Clone)]
pub struct TryCatchExpression {
    pub token: Token,
    pub try_block: BlockStatement,
    pub catch_var: Identifier, // Variable to hold the error
    pub catch_block: BlockStatement,
    pub span: SourceSpan,
}

impl Node for TryCatchExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!(
            "??? {} ?????({}) {}",
            self.try_block.string(),
            self.catch_var.string(),
            self.catch_block.string()
        )
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for TryCatchExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

/// Throw expression (????: ??? ???_??)
#[derive(Clone)]
pub struct ThrowExpression {
    pub token: Token,
    pub value: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for ThrowExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("??? {}", self.value.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for ThrowExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Shaheen Enhancements ====================

/// ????? ??? / ??? ?????? ???? (Type Alias)
/// ????: ??? ??? = ???
#[derive(Clone)]
pub struct TypeAliasStatement {
    pub token: Token,
    pub name: Identifier,
    pub underlying_type: Identifier,
    pub is_public: bool,
    pub span: SourceSpan,
}

impl Node for TypeAliasStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        if self.is_public {
            out.push_str("??? ");
        }
        out.push_str("??? ");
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

/// نوع مرتبط داخل صفة (Associated Type)
/// مثل: صنف Item;  أو  صنف Item: قابل_للطباعة;
#[derive(Clone)]
pub struct TraitAssociatedType {
    pub token: Token,
    pub name: Identifier,
    pub bounds: Vec<Identifier>,
    pub underlying_type: Option<Identifier>,
    pub span: SourceSpan,
}

impl Node for TraitAssociatedType {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.name.string());
        if !self.bounds.is_empty() {
            out.push_str(": ");
            let b: Vec<String> = self.bounds.iter().map(|b| b.string()).collect();
            out.push_str(&b.join(" + "));
        }
        if let Some(ut) = &self.underlying_type {
            out.push_str(" = ");
            out.push_str(&ut.string());
        }
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for TraitAssociatedType {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

/// ????? ??? / ????? (Trait)
/// ????: ??? ????? { ???? ????() }
#[derive(Clone)]
pub struct TraitStatement {
    pub token: Token,
    pub name: Identifier,
    pub methods: Vec<TraitMethod>,
    pub associated_types: Vec<TraitAssociatedType>,
    pub bounds: Vec<TraitBound>,
    pub where_clause: Option<WhereClause>,
    pub nested_traits: Vec<Identifier>,
    pub is_public: bool,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct TraitMethod {
    pub name: Identifier,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub default_body: Option<Box<dyn Statement>>,
    pub has_default_impl: bool,
    pub is_async: bool,
    pub span: SourceSpan,
}

impl Node for TraitStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        let mut out = String::new();
        if self.is_public {
            out.push_str("??? ");
        }
        out.push_str("??? ");
        out.push_str(&self.name.string());
        if !self.bounds.is_empty() {
            out.push_str(": ");
            let bound_strs: Vec<String> =
                self.bounds.iter().map(|b| b.trait_name.clone()).collect();
            out.push_str(&bound_strs.join(" + "));
            out.push_str(" ");
        }
        out.push_str("{ ");
        for method in &self.methods {
            if method.is_async {
                out.push_str("?????? ");
            }
            out.push_str("???? ");
            out.push_str(&method.name.string());
            out.push_str("(");
            let params: Vec<String> = method
                .parameters
                .iter()
                .map(|p| {
                    if let Some(ty) = &p.param_type {
                        format!("{}: {}", p.name.string(), ty.string())
                    } else {
                        p.name.string()
                    }
                })
                .collect();
            out.push_str(&params.join(", "));
            out.push_str(")");
            if let Some(ret) = &method.return_type {
                out.push_str(" ?? ");
                out.push_str(&ret.string());
            }
            out.push_str(" ");
        }
        for at in &self.associated_types {
            out.push_str(&at.string());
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
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ????? ???????? (Await)
#[derive(Clone)]
pub struct AwaitExpression {
    pub token: Token,
    pub value: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for AwaitExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("????? {}", self.value.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for AwaitExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

/// ????? ?????? (Block Expression)
/// ???? ???????? ????? { ... } ???? ?? ??????? ??? ???? ????????
#[derive(Clone)]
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
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

/// ??????? ??? (Import)
/// ????: ?????? "???????"
#[derive(Clone)]
pub struct ImportStatement {
    pub token: Token,
    pub path: StringLiteral,
    pub span: SourceSpan,
}

impl Node for ImportStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }

    fn string(&self) -> String {
        format!("?????? {}", self.path.string())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ImportStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Capture Mode ====================
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    Borrow,
    MutBorrow,
    Move,
}

#[derive(Debug, Clone)]
pub struct CapturedVariable {
    pub name: String,
    pub mode: CaptureMode,
}

// ==================== C-Style For Statement ====================
#[derive(Clone)]
pub struct CForStatement {
    pub token: Token,
    pub init: Option<Box<dyn Statement>>,
    pub condition: Option<Box<dyn Expression>>,
    pub update: Option<Box<dyn Expression>>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for CForStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let init_str = self.init.as_ref().map(|s| s.string()).unwrap_or_default();
        let cond_str = self
            .condition
            .as_ref()
            .map(|e| e.string())
            .unwrap_or_default();
        let update_str = self.update.as_ref().map(|e| e.string()).unwrap_or_default();
        format!(
            "({}; {}; {}) {{ {} }}",
            init_str,
            cond_str,
            update_str,
            self.body.string()
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for CForStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Break Statement ====================
#[derive(Clone)]
pub struct BreakStatement {
    pub token: Token,
    pub span: SourceSpan,
}

impl Node for BreakStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        "????".to_string()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for BreakStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Continue Statement ====================
#[derive(Clone)]
pub struct ContinueStatement {
    pub token: Token,
    pub span: SourceSpan,
}

impl Node for ContinueStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        "?????".to_string()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for ContinueStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Impl Trait Statement ====================
#[derive(Clone)]
pub struct ImplTraitStatement {
    pub token: Token,
    pub trait_name: Identifier,
    pub struct_name: Identifier,
    /// I9.3 (D1): explicit generic params declared inside `<>` — empty for concrete impls.
    pub type_params: Vec<TypeParameter>,
    /// I9.3: full impl target pattern (e.g. `ت`, `مصفوفة<ت>`, `عدد`). For simple
    /// identifier targets this equals `struct_name.value` (behavior-preserving).
    pub target_pattern: String,
    pub methods: Vec<Box<dyn Statement>>,
    pub span: SourceSpan,
}

impl Node for ImplTraitStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("implements ");
        out.push_str(&self.trait_name.string());
        out.push_str(" ?? ");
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

impl Statement for ImplTraitStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Switch Statement ====================
#[derive(Clone)]
pub struct SwitchArm {
    pub value: Box<dyn Expression>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

#[derive(Clone)]
pub struct SwitchStatement {
    pub token: Token,
    pub discriminant: Box<dyn Expression>,
    pub arms: Vec<SwitchArm>,
    pub default: Option<BlockStatement>,
    pub span: SourceSpan,
}

impl Node for SwitchStatement {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("????? ");
        out.push_str(&self.discriminant.string());
        out.push_str(" { ");
        for arm in &self.arms {
            out.push_str(&arm.value.string());
            out.push_str(" => ");
            out.push_str(&arm.body.string());
            out.push_str(", ");
        }
        if let Some(ref default) = self.default {
            out.push_str("??????? => ");
            out.push_str(&default.string());
        }
        out.push_str(" }");
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for SwitchStatement {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}

// ==================== Enum Constructor ====================
#[derive(Clone)]
pub struct EnumConstructor {
    pub token: Token,
    pub enum_name: Identifier,
    pub variant_name: Identifier,
    pub arguments: Vec<Box<dyn Expression>>,
    pub span: SourceSpan,
}

impl Node for EnumConstructor {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let args: Vec<String> = self.arguments.iter().map(|a| a.string()).collect();
        format!(
            "{}.{}({})",
            self.enum_name.string(),
            self.variant_name.string(),
            args.join(", ")
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for EnumConstructor {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== None Expression ====================
#[derive(Clone)]
pub struct NoneExpression {
    pub token: Token,
    pub span: SourceSpan,
}

impl Node for NoneExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        "?? ???".to_string()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for NoneExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Null Expression ====================
#[derive(Clone)]
pub struct NullExpression {
    pub token: Token,
    pub span: SourceSpan,
}

impl Node for NullExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        "????".to_string()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for NullExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Reference Expression ====================
#[derive(Clone)]
pub struct ReferenceExpression {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub is_mutable: bool,
    pub span: SourceSpan,
}

impl Node for ReferenceExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        if self.is_mutable {
            format!("&mut {}", self.expression.string())
        } else {
            format!("&{}", self.expression.string())
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for ReferenceExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Dereference Expression ====================
#[derive(Clone)]
pub struct DereferenceExpression {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for DereferenceExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        format!("*{}", self.expression.string())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for DereferenceExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Closure Literal ====================
pub struct ClosureLiteral {
    pub token: Token,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
    pub span: SourceSpan,
    pub is_move: bool,
    pub captures: std::cell::RefCell<Vec<CapturedVariable>>,
}

impl Node for ClosureLiteral {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        if self.is_move {
            out.push_str("??? ");
        }
        out.push_str("|");
        let params: Vec<String> = self.parameters.iter().map(|p| p.name.value.clone()).collect();
        out.push_str(&params.join(", "));
        out.push_str("| ");
        if let Some(ref ret) = self.return_type {
            out.push_str("?? ");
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

impl Expression for ClosureLiteral {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(ClosureLiteral {
            token: self.token.clone(),
            parameters: self.parameters.clone(),
            return_type: self.return_type.clone(),
            body: self.body.clone(),
            span: self.span,
            is_move: self.is_move,
            captures: std::cell::RefCell::new(self.captures.borrow().clone()),
        })
    }
}

impl Clone for ClosureLiteral {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            parameters: self.parameters.clone(),
            return_type: self.return_type.clone(),
            body: self.body.clone(),
            span: self.span,
            is_move: self.is_move,
            captures: std::cell::RefCell::new(self.captures.borrow().clone()),
        }
    }
}

// ==================== Conditional Expression ====================
pub enum ConditionalBranchKind {
    Condition(Box<dyn Expression>),
    IfLet(Pattern, Box<dyn Expression>),
    Pattern(Pattern),
    SwitchValue(Box<dyn Expression>),
    Default,
}

#[derive(Clone)]
pub struct ConditionalBranch {
    pub kind: ConditionalBranchKind,
    pub consequence: Box<dyn Expression>,
}

pub struct ConditionalExpression {
    pub token: Token,
    pub discriminant: Option<Box<dyn Expression>>,
    pub branches: Vec<ConditionalBranch>,
    pub default: Option<Box<dyn Expression>>,
    pub span: SourceSpan,
}

impl Node for ConditionalExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("????? ");
        if let Some(ref disc) = self.discriminant {
            out.push_str(&disc.string());
        }
        out.push_str(" { ");
        for branch in &self.branches {
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => out.push_str(&c.string()),
                ConditionalBranchKind::IfLet(p, i) => {
                    out.push_str("???_?? ");
                    out.push_str(&p.string());
                    out.push_str(" = ");
                    out.push_str(&i.string());
                }
                ConditionalBranchKind::Pattern(p) => out.push_str(&p.string()),
                ConditionalBranchKind::SwitchValue(v) => {
                    out.push_str("???? ");
                    out.push_str(&v.string());
                }
                ConditionalBranchKind::Default => out.push_str("???????"),
            }
            out.push_str(" => ");
            out.push_str(&branch.consequence.string());
            out.push_str(", ");
        }
        if let Some(ref default) = self.default {
            out.push_str("??????? => ");
            out.push_str(&default.string());
        }
        out.push_str(" }");
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for ConditionalExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

impl Clone for ConditionalExpression {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            discriminant: self.discriminant.as_ref().map(|e| e.clone_box()),
            branches: self.branches.clone(),
            default: self.default.as_ref().map(|e| e.clone_box()),
            span: self.span,
        }
    }
}

impl Clone for ConditionalBranchKind {
    fn clone(&self) -> Self {
        match self {
            Self::Condition(e) => Self::Condition(e.clone_box()),
            Self::IfLet(p, e) => Self::IfLet(p.clone(), e.clone_box()),
            Self::Pattern(e) => Self::Pattern(e.clone()),
            Self::SwitchValue(e) => Self::SwitchValue(e.clone_box()),
            Self::Default => Self::Default,
        }
    }
}

impl Node for Pattern {
    fn token_literal(&self) -> String {
        self.string()
    }
    fn string(&self) -> String {
        match self {
            Pattern::Wildcard => "_".to_string(),
            Pattern::IntLiteral(n) => n.to_string(),
            Pattern::StrLiteral(s) => format!("\"{}\"", s),
            Pattern::BoolLiteral(b) => b.to_string(),
            Pattern::Binding(name) => name.clone(),
            Pattern::EnumUnit { enum_name, variant } => format!("{}::{}", enum_name, variant),
            Pattern::EnumTuple {
                enum_name,
                variant,
                bindings,
            } => {
                format!("{}::{}({})", enum_name, variant, bindings.join(", "))
            }
            Pattern::Struct {
                struct_name,
                fields,
            } => {
                let fields_str: Vec<String> = fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, f.pattern.string()))
                    .collect();
                format!("{} {{ {} }}", struct_name, fields_str.join(", "))
            }
            Pattern::Array { patterns, rest } => {
                let mut s = patterns
                    .iter()
                    .map(|p| p.string())
                    .collect::<Vec<_>>()
                    .join(", ");
                if let Some(rest_name) = rest {
                    if !s.is_empty() {
                        s.push_str(", ");
                    }
                    s.push_str(&format!("..{}", rest_name));
                }
                format!("[{}]", s)
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                if *inclusive {
                    format!("{}..={}", start, end)
                } else {
                    format!("{}..{}", start, end)
                }
            }
            Pattern::Or(patterns) => patterns
                .iter()
                .map(|p| p.string())
                .collect::<Vec<_>>()
                .join(" | "),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for Pattern {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Pattern ====================
#[derive(Clone)]
pub enum Pattern {
    Wildcard,
    IntLiteral(i64),
    StrLiteral(String),
    BoolLiteral(bool),
    Binding(String),
    EnumUnit {
        enum_name: String,
        variant: String,
    },
    EnumTuple {
        enum_name: String,
        variant: String,
        bindings: Vec<String>,
    },
    Struct {
        struct_name: String,
        fields: Vec<StructPatternField>,
    },
    Array {
        patterns: Vec<Pattern>,
        rest: Option<String>,
    },
    Range {
        start: i64,
        end: i64,
        inclusive: bool,
    },
    Or(Vec<Pattern>),
}

#[derive(Clone)]
pub struct StructPatternField {
    pub name: String,
    pub pattern: Pattern,
}

impl Pattern {
    pub fn string(&self) -> String {
        match self {
            Pattern::Wildcard => "_".to_string(),
            Pattern::IntLiteral(v) => v.to_string(),
            Pattern::StrLiteral(s) => format!("\"{}\"", s),
            Pattern::BoolLiteral(b) => b.to_string(),
            Pattern::Binding(name) => name.clone(),
            Pattern::EnumUnit { enum_name, variant } => format!("{}.{}", enum_name, variant),
            Pattern::EnumTuple {
                enum_name,
                variant,
                bindings,
            } => format!("{}.{}({})", enum_name, variant, bindings.join(", ")),
            Pattern::Struct {
                struct_name,
                fields,
            } => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, f.pattern.string()))
                    .collect();
                format!("{} {{ {} }}", struct_name, fs.join(", "))
            }
            Pattern::Array { patterns, rest } => {
                let mut parts: Vec<String> = patterns.iter().map(|p| p.string()).collect();
                if let Some(r) = rest {
                    parts.push(format!("..{}", r));
                }
                format!("[{}]", parts.join(", "))
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                if *inclusive {
                    format!("{}..={}", start, end)
                } else {
                    format!("{}..{}", start, end)
                }
            }
            Pattern::Or(patterns) => {
                let ps: Vec<String> = patterns.iter().map(|p| p.string()).collect();
                ps.join(" | ")
            }
        }
    }
}

// ==================== Loop Expression ====================
pub enum LoopKind {
    While(Box<dyn Expression>),
    Repeat(Box<dyn Expression>),
}

pub struct LoopExpression {
    pub token: Token,
    pub kind: LoopKind,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for LoopExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        match &self.kind {
            LoopKind::While(cond) => {
                format!("????? {} {{ {} }}", cond.string(), self.body.string())
            }
            LoopKind::Repeat(count) => {
                format!("??? {} {{ {} }}", count.string(), self.body.string())
            }
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for LoopExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

impl Clone for LoopExpression {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            kind: self.kind.clone(),
            body: self.body.clone(),
            span: self.span,
        }
    }
}

impl Clone for LoopKind {
    fn clone(&self) -> Self {
        match self {
            Self::While(e) => Self::While(e.clone_box()),
            Self::Repeat(e) => Self::Repeat(e.clone_box()),
        }
    }
}

// ==================== Some Expression ====================
#[derive(Clone)]
pub struct SomeExpression {
    pub token: Token,
    pub value: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for SomeExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        format!("???({})", self.value.string())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for SomeExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Question Expression ====================
#[derive(Clone)]
pub struct QuestionExpression {
    pub token: Token,
    pub expression: Box<dyn Expression>,
    pub span: SourceSpan,
}

impl Node for QuestionExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        format!("{}?", self.expression.string())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for QuestionExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== If-Let Expression ====================
#[derive(Clone)]
pub struct IfLetExpression {
    pub token: Token,
    pub pattern: Pattern,
    pub initializer: Box<dyn Expression>,
    pub consequence: BlockStatement,
    pub alternative: Option<Box<dyn Statement>>,
    pub span: SourceSpan,
}

impl Node for IfLetExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("???_?? ");
        out.push_str(&self.pattern.string());
        out.push_str(" = ");
        out.push_str(&self.initializer.string());
        out.push_str(" { ");
        out.push_str(&self.consequence.string());
        out.push_str(" }");
        if let Some(ref alt) = self.alternative {
            out.push_str(" ???? ");
            out.push_str(&alt.string());
        }
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for IfLetExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== While-Let Expression ====================
#[derive(Clone)]
pub struct WhileLetExpression {
    pub token: Token,
    pub pattern: Pattern,
    pub initializer: Box<dyn Expression>,
    pub body: BlockStatement,
    pub span: SourceSpan,
}

impl Node for WhileLetExpression {
    fn token_literal(&self) -> String {
        self.token.clone().into_string()
    }
    fn string(&self) -> String {
        let mut out = String::new();
        out.push_str("?????_?? ");
        out.push_str(&self.pattern.string());
        out.push_str(" = ");
        out.push_str(&self.initializer.string());
        out.push_str(" { ");
        out.push_str(&self.body.string());
        out.push_str(" }");
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Expression for WhileLetExpression {
    fn expression_node(&self) {}
    fn clone_box(&self) -> Box<dyn Expression> {
        Box::new(self.clone())
    }
}

// ==================== Receiver (method self parameter) ====================
#[derive(Debug, Clone, PartialEq)]
pub enum Receiver {
    SelfRef,
    SelfMutRef,
    SelfValue,
}

// ==================== Trait Bound ====================
#[derive(Debug, Clone)]
pub struct TraitBound {
    pub trait_name: String,
    pub generic_args: Vec<String>,
}

// ==================== Where Clause ====================
#[derive(Debug, Clone)]
pub struct WhereClause {
    pub bounds: Vec<(String, Vec<TraitBound>)>,
}

// ==================== Struct Method ====================
#[derive(Clone)]
pub struct StructMethod {
    pub name: Identifier,
    pub parameters: Vec<FunctionParameter>,
    pub return_type: Option<Identifier>,
    pub body: BlockStatement,
    pub receiver: Option<Receiver>,
    pub is_public: bool,
    pub is_async: bool,
    pub span: SourceSpan,
}

impl Node for StructMethod {
    fn token_literal(&self) -> String {
        self.name.token_literal()
    }
    fn string(&self) -> String {
        self.name.string()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Statement for StructMethod {
    fn statement_node(&self) {}
    fn clone_box(&self) -> Box<dyn Statement> {
        Box::new(self.clone())
    }
}
