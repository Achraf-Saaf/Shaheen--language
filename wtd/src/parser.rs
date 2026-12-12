use crate::ast::{
    ArrayLiteral, AwaitExpression, BlockExpression, BlockStatement, BooleanLiteral, BreakStatement,
    CForStatement, CallExpression, CastExpression, ClosureLiteral, ConstStatement,
    ContinueStatement, EnumStatement, EnumVariant, Expression, ExpressionStatement,
    ExternStatement, FieldAccess, FloatLiteral, ForStatement, FunctionLiteral, FunctionParameter,
    FunctionStatement, Identifier, IfExpression, IfLetExpression, ImplStatement,
    ImplTraitStatement, ImportStatement, IndexExpression, InfixExpression, InputStatement,
    IntegerLiteral, MatchArm, MatchExpression, MethodCall, NoneExpression, NullExpression, Pattern,
    PrefixExpression, PrintStatement, Program, Receiver, ReferenceExpression, RepeatExpression,
    ReturnStatement, SliceExpression, SomeExpression, Statement, StringLiteral, StructField,
    StructFieldValue, StructLiteral, StructMethod, StructStatement, SwitchArm, SwitchStatement,
    ThrowExpression, TraitAssociatedType, TraitBound, TraitMethod, TraitStatement,
    TryCatchExpression, TypeAliasStatement, TypeParameter, TypeParameterKind, UnsafeBlockStatement,
    VarStatement, WhileExpression,
};
use crate::compiler_session::CompilerSession;
use crate::lexer::Lexer;
use crate::source_manager::{BytePos, FileId, SourceSpan};
use crate::token::Token;

/// A structured syntax diagnostic (SH-UNIFICATION-01 phase 4, M1).
///
/// `errors()` keeps returning the same `Vec<String>` for every existing
/// consumer; this vector adds the stable code, the byte span (anchored at the
/// *first* character of the offending token), and a stable message key so CLI,
/// library, and LSP can render the same identity.
#[derive(Clone, Debug)]
pub struct ParseDiagnostic {
    /// Stable `E1xxx` code. `E10001` generic, `E10002` illegal token,
    /// `E10003` unclosed block (D-1), `E10004` reserved for D-7.
    pub code: &'static str,
    pub span: SourceSpan,
    pub message_key: &'static str,
    pub message: String,
}

#[derive(PartialEq, PartialOrd)]
enum Precedence {
    Lowest = 1,
    Or,          // أو
    And,         // و
    BitwiseOr,   // |
    BitwiseXor,  // ^
    BitwiseAnd,  // &
    Equals,      // ==
    LessGreater, // > أو <
    Shift,       // <<, >>
    Sum,         // +
    Product,     // *
    Prefix,      // -س أو !س، ليس، ~
    Call,        // دالة()
    Cast,        // س كـ نوع
    Index,       // قائمة[0]
    Dot,         // حقل.مثال
}

pub struct Parser<'a> {
    l: Lexer<'a>,
    cur_token: Token,
    peek_token: Token,
    errors: Vec<String>,
    /// DX-2: parallel (byte_pos, line, char_col) captured at the moment each
    /// parse error is pushed. Kept in sync with `errors` (same length).
    error_locations: Vec<(usize, usize, usize)>,
    /// M1: structured view of the same diagnostics (code + byte span + key).
    /// Same length and order as `errors` / `error_locations`.
    diagnostics: Vec<ParseDiagnostic>,
    in_condition: bool,
    _session: &'a mut CompilerSession,
    _file_id: FileId,
    token_pos: usize, // temporary: token position counter for debugging
    // Real byte offsets (in the source string) delimiting the current and peek tokens.
    // `*_end` is the byte offset right after the token's last character, which is
    // where the following token starts (whitespace/comments are skipped lazily).
    cur_token_start: usize,
    cur_token_end: usize,
    peek_token_start: usize,
    peek_token_end: usize,
    // 1-based line / 1-based char column of the *start* of each token.
    cur_token_line: usize,
    cur_token_column: usize,
    peek_token_line: usize,
    peek_token_column: usize,
}

/// # Parser Loop Invariant
///
/// Any `while` or `loop` that calls an `Option`-returning parse function must guarantee
/// ONE of:
///   - Token stream progress: `self.next_token()` is called before the next iteration,
///   - Loop exit: `break` or `return` ends the iteration.
///
/// Violating this creates an infinite loop that grows `self.errors` until OOM.
/// If you add a new `if let Some(...)` inside a `while`, always add the `else` branch.
///
/// ── ProgressGuard ─────────────────────────────────────────────────
///
/// Guards parser loops against infinite iteration.  Every critical `while` / `loop`
/// should call `guard.tick(self)` once per iteration (typically at the bottom).
///
/// Two layers of protection:
///   1. **Progress check** — if `parser.token_pos` has not changed since the last
///      tick, the loop is not consuming tokens.  In debug builds this fires a
///      `debug_assert!`; in release builds it calls `next_token()` to recover.
///   2. **Iteration limit** — a hard cap (`MAX_PARSER_ITERATIONS = 10_000`)
///      prevents runaway allocation even if the progress check is defeated.
pub struct ProgressGuard {
    context: &'static str,
    last_pos: usize,
    iteration: usize,
}

/// Hard limit on parser loop iterations (secondary defence).
const MAX_PARSER_ITERATIONS: usize = 10_000;

impl ProgressGuard {
    pub fn new(context: &'static str, initial_pos: usize) -> Self {
        Self {
            context,
            last_pos: initial_pos,
            iteration: 0,
        }
    }

    /// Call once per loop iteration. Returns `true` to continue, `false` to break.
    ///
    /// The **first** call always records the starting position and returns `true`.
    /// Subsequent calls check that `parser.token_pos` has changed since the last tick.
    ///
    /// Behaviour when stuck:
    ///   - **Debug**: `debug_assert!` + `false` (stop).
    ///   - **Release**: calls `parser.next_token()` once to attempt recovery + `false`.
    pub fn tick(&mut self, parser: &mut Parser) -> bool {
        let current = parser.token_pos;

        // First call: record position, skip progress check (no baseline yet)
        if self.iteration == 0 {
            self.last_pos = current;
            self.iteration = 1;
            return true;
        }

        self.iteration += 1;

        // Layer 1 — progress check
        if current == self.last_pos {
            debug_assert!(
                false,
                "Parser stuck in '{}' at position {}. cur_token={:?}",
                self.context, current, parser.cur_token
            );
            // Recovery in release builds
            parser.next_token();
            parser.push_error(format!(
                "خطأ داخلي: المحلل توقف عن التقدم في '{}'",
                self.context
            ));
            return false;
        }

        self.last_pos = current;

        // Layer 2 — iteration limit (applied after first tick)
        if self.iteration > MAX_PARSER_ITERATIONS + 1 {
            parser.push_error(format!(
                "خطأ داخلي: تجاوز عدد التكرارات المسموح به في '{}'",
                self.context
            ));
            return false;
        }

        true
    }
}

impl<'a> Parser<'a> {
    pub fn new(mut l: Lexer<'a>, session: &'a mut CompilerSession, file_id: FileId) -> Self {
        let cur_token = l.next_token();
        let p2_start = l.token_start();
        let p2_end = l.token_end();
        let p2_line = l.token_start_line();
        let p2_column = l.token_start_column();
        let peek_token = l.next_token();
        let p3_start = l.token_start();
        let p3_end = l.token_end();
        let p3_line = l.token_start_line();
        let p3_column = l.token_start_column();

        Self {
            l,
            cur_token,
            peek_token,
            errors: Vec::new(),
            error_locations: Vec::new(),
            diagnostics: Vec::new(),
            in_condition: false,
            _session: session,
            _file_id: file_id,
            token_pos: 0,
            cur_token_start: p2_start,
            cur_token_end: p2_end,
            peek_token_start: p3_start,
            peek_token_end: p3_end,
            cur_token_line: p2_line,
            cur_token_column: p2_column,
            peek_token_line: p3_line,
            peek_token_column: p3_column,
        }
    }

    pub fn errors(&self) -> &Vec<String> {
        &self.errors
    }

    /// M1: structured diagnostics aligned 1:1 with `errors()`.
    pub fn diagnostics(&self) -> &[ParseDiagnostic] {
        &self.diagnostics
    }

    /// DX-2/M1: push a parse error, anchored at the **start** of the current
    /// token. This used to sample `self.l.get_position()`, which is the lexer
    /// cursor *after* the current token (and after the peek token was lexed),
    /// so every CLI position pointed one or more tokens too far.
    fn push_error(&mut self, msg: String) {
        let start = self.cur_token_start;
        let end = self.cur_token_end.max(start);
        let line = self.cur_token_line;
        let col = self.cur_token_column;
        self.push_diagnostic_at("E10001", "syntax-error", msg, start, end, line, col);
    }

    /// Push a diagnostic with an explicit code/key at an explicit token span.
    /// `line`/`col` are 1-based and align with the lexer's convention.
    #[allow(clippy::too_many_arguments)]
    fn push_diagnostic_at(
        &mut self,
        code: &'static str,
        key: &'static str,
        msg: String,
        start: usize,
        end: usize,
        line: usize,
        col: usize,
    ) {
        self.diagnostics.push(ParseDiagnostic {
            code,
            span: SourceSpan::new(
                self._file_id,
                BytePos::from_u32(start as u32),
                BytePos::from_u32(end as u32),
            ),
            message_key: key,
            message: msg.clone(),
        });
        self.error_locations.push((start, line, col));
        self.errors.push(msg);
    }

    /// E10002 — a character the lexer could not classify. The message text is
    /// unchanged from the historical fallback; only the identity/position are new.
    fn push_illegal_token(&mut self) {
        let msg = format!(
            "لا يوجد معرب بادئ للرمز {:?} في السطر (pos:{})",
            self.cur_token, self.token_pos
        );
        let start = self.cur_token_start;
        let end = self.cur_token_end.max(start);
        let line = self.cur_token_line;
        let col = self.cur_token_column;
        self.push_diagnostic_at("E10002", "illegal-token", msg, start, end, line, col);
    }

    /// DX-2: (byte_pos, line, char_col) for each parse error, aligned with
    /// `errors()`. `char_col` is 1-based, char-counted (lexer convention).
    pub fn error_locations(&self) -> &[(usize, usize, usize)] {
        &self.error_locations
    }

    /// الحصول على الموقع الحالي للم lexer
    pub fn get_position(&self) -> (usize, usize, usize) {
        self.l.get_position()
    }

    /// Span covering exactly the current token.
    fn cur_span(&self) -> SourceSpan {
        SourceSpan::new(
            self._file_id,
            BytePos::from_u32(self.cur_token_start as u32),
            BytePos::from_u32(self.cur_token_end as u32),
        )
    }

    /// Span from `start` (a byte offset captured at the beginning of a construct)
    /// up to the end of the current token.
    fn span_between(&self, start: usize) -> SourceSpan {
        SourceSpan::new(
            self._file_id,
            BytePos::from_u32(start as u32),
            BytePos::from_u32(self.cur_token_end as u32),
        )
    }

    /// إنشاء معرف (أبسط شكل)
    #[allow(dead_code)]
    fn identifier(&self, value: String) -> Identifier {
        Identifier {
            span: self.cur_span(),
            token: Token::Identifier(value.clone()),
            value,
        }
    }

    // ==================== Error Recovery ====================

    /// Tokens that can start a new statement - recovery points
    #[allow(dead_code)]
    fn is_field_name_token(token: &Token) -> bool {
        matches!(
            token,
            Token::Identifier(_)
                | Token::Type(_)
                | Token::Public
                | Token::Async
                | Token::True
                | Token::False
                | Token::Null
                | Token::As
                | Token::For
                | Token::From
                | Token::To
                | Token::Extern
                | Token::Struct
                | Token::Enum
                | Token::Function
                | Token::Return
                | Token::If
                | Token::Else
                | Token::While
                | Token::Print
                | Token::Import
                | Token::Var
                | Token::Const
                | Token::Match
                | Token::Switch
                | Token::Case
                | Token::Default
                | Token::Try
                | Token::Catch
                | Token::Throw
                | Token::Break
                | Token::Continue
                | Token::Repeat
                | Token::Impl
                | Token::ImplTrait
                | Token::Trait
                | Token::TypeAlias
                | Token::Some
                | Token::None
                | Token::Let
                | Token::IfLet
                | Token::ElseIf
                | Token::WhileLet
                | Token::Closure
                | Token::Move
                | Token::Unsafe
                | Token::Input
                | Token::And
                | Token::Or
                | Token::Not
        )
    }

    fn is_expression_start(token: &Token) -> bool {
        matches!(
            token,
            Token::Identifier(_)
                | Token::Number(_)
                | Token::Float(_)
                | Token::StringLiteral(_)
                | Token::Some
                | Token::None
                | Token::True
                | Token::False
                | Token::Bang
                | Token::Minus
                | Token::Not
                | Token::Tilde
                | Token::Asterisk
                | Token::LParen
                | Token::If
                | Token::While
                | Token::Repeat
                | Token::Function
                | Token::Await
                | Token::LBracket
                | Token::Match
                | Token::Try
                | Token::Throw
                | Token::Type(_)
                | Token::Null
                | Token::Ampersand
                | Token::MutRef
                | Token::Pipe
                | Token::Move
                | Token::Arrow
                | Token::As
                | Token::For
                | Token::From
                | Token::To
        )
    }

    fn is_statement_start(token: &Token) -> bool {
        matches!(
            token,
            Token::Var
                | Token::Return
                | Token::Unsafe
                | Token::Print
                | Token::Input
                | Token::Function
                | Token::Extern
                | Token::For
                | Token::Struct
                | Token::Enum
                | Token::Impl
                | Token::While
                | Token::Repeat
                | Token::If
                | Token::LBrace
                | Token::Import
                | Token::EOF
        )
    }

    /// Skip tokens until a recovery point is found
    #[allow(dead_code)]
    fn recover_to_statement_start(&mut self) {
        while !Self::is_statement_start(&self.cur_token) && self.cur_token != Token::EOF {
            self.next_token();
        }
    }

    /// Try to recover from an error at current position
    #[allow(dead_code)]
    fn recover_from_error(&mut self) -> bool {
        // Skip the current token and look for a recovery point
        self.next_token();

        // Skip any tokens until we find a statement start or block end
        while !Self::is_statement_start(&self.cur_token)
            && self.cur_token != Token::RBrace
            && self.cur_token != Token::EOF
        {
            self.next_token();
        }

        // If we found a statement start or block end, recovery succeeded
        Self::is_statement_start(&self.cur_token) || self.cur_token == Token::RBrace
    }

    fn next_token(&mut self) {
        self.cur_token = self.peek_token.clone();
        self.cur_token_start = self.peek_token_start;
        self.cur_token_end = self.peek_token_end;
        self.cur_token_line = self.peek_token_line;
        self.cur_token_column = self.peek_token_column;
        self.peek_token = self.l.next_token();
        self.peek_token_start = self.l.token_start();
        self.peek_token_end = self.l.token_end();
        self.peek_token_line = self.l.token_start_line();
        self.peek_token_column = self.l.token_start_column();
        self.token_pos += 1;
    }

    // Helper to peek nth token ahead without consuming
    fn peek_nth_is(&self, expected: Token, n: usize) -> bool {
        if n == 0 {
            return self.cur_token == expected;
        }
        if n == 1 {
            return self.peek_token == expected;
        }
        // For n > 1, we'd need to clone the lexer and peek ahead
        // For now, just return false for simplicity
        false
    }

    fn peek_nth_is_identifier(&self, n: usize) -> bool {
        if n == 0 {
            return matches!(self.cur_token, Token::Identifier(_));
        }
        if n == 1 {
            return matches!(self.peek_token, Token::Identifier(_));
        }
        false
    }

    fn parse_type_params_list(&mut self) -> Vec<TypeParameter> {
        if self.peek_token_is(Token::Lt) {
            self.next_token(); // consume <
            let mut params = Vec::new();
            loop {
                let is_const = self.peek_token_is(Token::Const);
                if is_const {
                    self.next_token(); // consume ثابت
                }
                self.next_token();
                if let Token::Identifier(_) = &self.cur_token {
                    let param_name = Identifier {
                        span: SourceSpan::default(),
                        token: self.cur_token.clone(),
                        value: Parser::identifier_value_from_token(&self.cur_token),
                    };
                    let mut kind = TypeParameterKind::Type;
                    let mut bounds = Vec::new();
                    if self.peek_token_is(Token::Slice) {
                        self.next_token();
                        if is_const {
                            // Const param: ثابت N: عدد → the type annotation is the identifier/type after :
                            self.next_token();
                            let ty = Some(Identifier {
                                span: SourceSpan::default(),
                                token: self.cur_token.clone(),
                                value: Parser::identifier_value_from_token(&self.cur_token),
                            });
                            kind = TypeParameterKind::Const { ty };
                        } else {
                            // Type param with trait bounds: T: قابل_للطباعة + نسخ
                            // (ADR-009 Amendment 01 / D3 / F5: فاصل القيود + فقط — الـ Grammar هو المرجع)
                            loop {
                                self.next_token();
                                if let Token::Identifier(_) = &self.cur_token {
                                    bounds.push(Identifier {
                                        span: SourceSpan::default(),
                                        token: self.cur_token.clone(),
                                        value: Parser::identifier_value_from_token(&self.cur_token),
                                    });
                                    if self.peek_token_is(Token::Plus) {
                                        self.next_token();
                                    } else if self.peek_token_is(Token::Comma) {
                                        // I9.3.2.2 (F5): reject comma in bounds — Grammar requires + only
                                        self.push_error(
                                            format!("خطأ نحوي: فاصل القيود يجب أن يكون '+' وليس ','. استخدم 'ت: قائمة + نسخ' بدلاً من 'ت: قائمة، نسخ'")
                                        );
                                        return vec![]; // Return empty to indicate error
                                    } else {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                    } else if is_const {
                        // Const param without type annotation: ثابت N
                        kind = TypeParameterKind::Const { ty: None };
                    }
                    params.push(TypeParameter {
                        name: param_name,
                        bounds,
                        kind,
                    });
                    if self.peek_token_is(Token::Gt) {
                        self.next_token(); // consume >
                        break;
                    } else if self.peek_token_is(Token::Comma) {
                        self.next_token(); // consume comma before continue (so loop's next_token gets the param name)
                        continue;
                    } else {
                        break;
                    }
                } else {
                    // #170 (AO-PARSER-RESERVED-GENERIC-SILENT-DROP-01): a reserved
                    // keyword inside the parameter list used to fall through to the
                    // delimiter branch below and vanish, producing a "valid"
                    // declaration with a truncated parameter list (measured:
                    // `دالة زوج<ت، ك>(أ: ت) -> ت` parsed with ZERO errors and `ك`
                    // simply disappeared). A type-parameter name is an identifier;
                    // anything else is a hard syntax error. The wording avoids the
                    // bound-separator phrases (`فاصل`/`قيود`) that the impl path
                    // treats as the recoverable "return empty params" signal.
                    self.push_error(format!(
                        "خطأ نحوي: اسم معامل النوع يجب أن يكون معرّفاً صالحاً، ووجدنا {:?}. الكلمات المحجوزة (مثل 'ك') لا تصلح معاملات أنواع",
                        self.cur_token
                    ));
                    // Skip to the closing delimiter so the caller resumes on the
                    // declaration itself instead of cascading on the bad token.
                    while !matches!(self.cur_token, Token::Gt | Token::Shr | Token::EOF) {
                        self.next_token();
                    }
                    if matches!(self.cur_token, Token::Gt) {
                        self.next_token();
                    }
                    break;
                }
            }
            params
        } else {
            vec![]
        }
    }

    pub fn parse_program(&mut self) -> Program {
        let mut program = Program {
            span: SourceSpan::default(),
            statements: Vec::new(),
        };

        let mut guard = ProgressGuard::new("parse_program", self.token_pos);
        while self.cur_token != Token::EOF {
            if !guard.tick(self) {
                break;
            }

            // Skip any closing braces at the statement level
            while self.current_token_is(Token::RBrace) {
                self.next_token();
            }

            if self.cur_token == Token::EOF {
                break;
            }

            let stmt = self.parse_statement();
            if let Some(s) = stmt {
                program.statements.push(s);
                // After successfully parsing a statement, advance to the next token
                self.next_token();
            } else {
                // If parsing failed, advance to prevent infinite loop
                self.next_token();
            }
        }

        // AO-PROGRAM-SPAN-01 — the root node must carry the file it was parsed from.
        //
        // This used to be `SourceSpan::default()`, whose `FileId::from_u32(0)` is the
        // sentinel `source_manager.rs` documents as "Must NEVER reach
        // display/snippet/line_col/Diagnostics/MIR/Backend". Real files start at 1
        // (`FileId::new()` is atomic from 1), so anything that asked the root for its
        // location got "no file" — `ownership_gate_identity_real_tests::
        // test_program_id_from_real_program` asserts exactly that and was red.
        //
        // `start` is the byte the unit begins at; `end` is where the walk stopped
        // (EOF), so the span covers the whole translation unit.
        program.span = SourceSpan::new(
            self._file_id,
            BytePos::from_u32(0),
            BytePos::from_u32(self.cur_token_start as u32),
        );

        program
    }

    fn parse_statement(&mut self) -> Option<Box<dyn Statement>> {
        match self.cur_token {
            Token::Var => self.parse_var_statement(),
            Token::Const => self.parse_const_statement(),
            Token::Return => self.parse_return_statement(),
            Token::Unsafe => self.parse_unsafe_block_statement(),
            Token::Print => self.parse_print_statement(),
            Token::Input => self.parse_input_statement(),
            Token::Function => self.parse_function_statement(false, false),
            Token::Public => {
                // Modifiers
                if self.peek_token_is(Token::Function) {
                    self.next_token();
                    self.parse_function_statement(true, false)
                } else if self.peek_token_is(Token::Async) {
                    self.next_token(); // => Async
                    if self.peek_token_is(Token::Function) {
                        self.next_token(); // => Function
                        self.parse_function_statement(true, true)
                    } else if self.peek_token_is(Token::Trait) {
                        self.next_token(); // => Trait
                        self.parse_trait_statement(true)
                    } else {
                        self.push_error(format!(
                            "غير متوقع بعد 'عام تزامني': {:?}",
                            self.peek_token
                        ));
                        None
                    }
                } else if self.peek_token_is(Token::Trait) {
                    self.next_token();
                    self.parse_trait_statement(true)
                } else if self.peek_token_is(Token::TypeAlias) {
                    self.next_token();
                    self.parse_type_alias_statement(true)
                } else {
                    self.push_error(format!("غير متوقع بعد 'عام': {:?}", self.peek_token));
                    None
                }
            }
            Token::Async => {
                if self.peek_token_is(Token::Function) {
                    self.next_token();
                    self.parse_function_statement(false, true)
                } else {
                    self.push_error(format!("غير متوقع بعد 'تزامني': {:?}", self.peek_token));
                    None
                }
            }
            Token::Trait => self.parse_trait_statement(false),
            Token::TypeAlias => self.parse_type_alias_statement(false),
            Token::Extern => self.parse_extern_statement(),
            Token::For => self.parse_for_statement(),
            Token::Struct => self.parse_struct_statement(),
            Token::Enum => self.parse_enum_statement(),
            Token::Impl => self.parse_impl_statement(),
            Token::ImplTrait => self.parse_impl_trait_statement(),
            Token::Throw => self.parse_throw_statement(),
            Token::Break => self.parse_break_statement(),
            Token::Continue => self.parse_continue_statement(),
            Token::Switch => self.parse_switch_statement(),
            Token::Import => self.parse_import_statement(),
            Token::LBrace => {
                // Spec 02_syntax.md §2.9: `statement ::= block` — a `{ ... }`
                // block is a valid statement (explicit scoping). Previously the
                // `{` fell through to parse_expression_statement (which errors
                // on LBrace and skips it), mangling the surrounding statements.
                let block = self.parse_block_statement();
                Some(Box::new(block))
            }
            Token::Semicolon => None, // skip empty statement
            Token::RBrace => None,    // already at end of block
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_throw_statement(&mut self) -> Option<Box<dyn Statement>> {
        // Parse the throw expression
        let throw_expr = self.parse_throw_expression()?;

        Some(Box::new(ExpressionStatement {
            span: SourceSpan::default(),
            token: Token::Throw,
            expression: Some(throw_expr),
        }))
    }

    fn parse_import_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek_string_literal() {
            return None;
        }

        let path = StringLiteral {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::StringLiteral(val) => val.clone(),
                _ => String::from(""),
            },
        };

        Some(Box::new(ImportStatement {
            span: SourceSpan::default(),
            token,
            path,
        }))
    }

    fn parse_expression_statement(&mut self) -> Option<Box<dyn Statement>> {
        let start = self.cur_token_start;
        // CONTRACT-134 / E10005: remember where the expression began so a
        // swallowed continuation can be anchored at the token that should have
        // started a new statement.
        let expr_first_line = self.cur_token_line;
        let expr = self.parse_expression(Precedence::Lowest);

        if expr.is_none() {
            // Expression parsing failed - skip this token to avoid infinite loop
            self.next_token();
            return None;
        }

        // CONTRACT-134 (#134, decision D-2/E10005): `*س = 3` followed by
        // `*س = 4` used to merge into ONE expression, so two stores became one
        // and no diagnostic was ever issued. `parse_expression` stops at the
        // operator it decided not to consume, so the PEEK token is the start of
        // the next statement. A prefix-only operator on a LATER line can not be
        // a continuation of the previous line: it is a new statement whose
        // separator is missing.
        // CONTRACT-134 / E10005 boundary: an expression that ends at `}` is
        // grammatically complete on its own (`إذا ... { }`, `بينما ... { }`,
        // `طابق ... { }`, a bare block, a struct literal, or an assignment
        // whose value ends at `}`). A `*`/`!`/`~` on a later line cannot be a
        // continuation of a `}`, so it starts a NEW statement and needs no
        // separator. Without this guard the self-host lexer (`compiler/lexer.sha`)
        // is falsely rejected five times: `إذا ... { اكسر }` followed by
        // `*س = س_تقديم;` is a measured false positive, not a swallowed store.
        let ended_at_block = self.current_token_is(Token::RBrace);
        if !ended_at_block
            && self.peek_token_line > expr_first_line
            && self.is_statement_start_after_expression()
        {
            let (line, col, start_b, end_b) = (
                self.peek_token_line,
                self.peek_token_column,
                self.peek_token_start,
                self.peek_token_end.max(self.peek_token_start),
            );
            self.push_diagnostic_at(
                "E10005",
                "missing-statement-separator",
                format!(
                    "عبارة غير منتهية: يُتوقع ';' قبل {:?} في بداية العبارة التالية",
                    self.peek_token
                ),
                start_b,
                end_b,
                line,
                col,
            );
        }

        // Don't advance here - the caller will handle it

        let stmt = ExpressionStatement {
            span: self.span_between(start),
            token: self.cur_token.clone(),
            expression: expr,
        };

        Some(Box::new(stmt))
    }

    fn parse_var_statement(&mut self) -> Option<Box<dyn Statement>> {
        let start = self.cur_token_start;
        let var_token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: self.cur_span(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        let mut var_type = None;
        if self.peek_token_is(Token::Slice) {
            // ':'
            self.next_token();
            // Allow dyn keyword or identifier for type annotations
            let is_dyn = self.peek_token_is(Token::Dyn);
            if is_dyn || !Self::identifier_value_from_token(&self.peek_token).is_empty() {
                self.next_token();
                let type_value = if is_dyn {
                    // dyn Trait syntax
                    if !self.expect_peek_identifier() {
                        self.push_error(format!(
                            "خطأ: كنا نتوقع اسم الصفة بعد 'dyn'، لكن وجدنا: {:?}",
                            self.cur_token
                        ));
                        "dyn".to_string()
                    } else {
                        let trait_name = Parser::identifier_value_from_token(&self.cur_token);
                        format!("dyn {}", trait_name)
                    }
                } else {
                    // Regular type
                    self.parse_type_name()
                };
                var_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: type_value,
                });
            }
        }

        // C2 (D3): an ANNOTATED declaration may omit its initializer
        // (`متغير أ: مصفوفة[عدد, 2+3]`) — the type annotation still flows to
        // semantic analysis, which evaluates any const size via the single
        // engine. Without an annotation, `= value` stays mandatory.
        let value = if self.peek_token_is(Token::Assign) {
            self.next_token(); // advance to the Assign token
            self.next_token(); // تجاوز الـ Assign

            // Check if this is a closure literal: |params| { body }
            let v = if self.current_token_is(Token::Pipe) && self.peek_nth_is_identifier(1) {
                self.parse_closure_literal()
            } else {
                self.parse_expression(Precedence::Lowest)
            };

            if v.is_none() {
                return None;
            }
            v
        } else if var_type.is_some() {
            None
        } else {
            self.peek_error(Token::Assign);
            return None;
        };

        // Don't advance here - the caller will handle it

        Some(Box::new(VarStatement {
            span: self.span_between(start),
            token: var_token,
            name,
            var_type,
            value,
        }))
    }

    fn parse_const_statement(&mut self) -> Option<Box<dyn Statement>> {
        let start = self.cur_token_start;
        let const_token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: self.cur_span(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        let mut const_type = None;
        if self.peek_token_is(Token::Slice) {
            // ':'
            self.next_token();
            if !Self::identifier_value_from_token(&self.peek_token).is_empty() {
                self.next_token();
                const_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: self.parse_type_name(),
                });
            }
        }

        if !self.expect_peek(Token::Assign) {
            return None;
        }

        self.next_token(); // تجاوز الـ Assign

        let value = self.parse_expression(Precedence::Lowest);

        if value.is_none() {
            return None;
        }

        // Don't advance here - the caller will handle it

        Some(Box::new(ConstStatement {
            span: self.span_between(start),
            token: const_token,
            name,
            const_type,
            value,
        }))
    }

    fn parse_return_statement(&mut self) -> Option<Box<dyn Statement>> {
        let stmt_token = self.cur_token.clone();

        // Only advance past `رجع` if the next token can start a return expression.
        // Otherwise keep cur_token at `رجع` so the caller's next_token() lands on
        // the closing brace instead of skipping it (which swallowed following
        // statements inside the same block).
        let return_value = if Self::is_expression_start(&self.peek_token) {
            self.next_token();
            self.parse_expression(Precedence::Lowest)
        } else {
            None
        };

        Some(Box::new(ReturnStatement {
            span: SourceSpan::default(),
            token: stmt_token,
            return_value,
        }))
    }

    fn parse_break_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();
        Some(Box::new(BreakStatement {
            span: SourceSpan::default(),
            token,
        }))
    }

    fn parse_continue_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();
        Some(Box::new(ContinueStatement {
            span: SourceSpan::default(),
            token,
        }))
    }

    fn parse_switch_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LParen) {
            return None;
        }
        self.next_token();
        let discriminant = self.parse_expression(Precedence::Lowest)?;
        if !self.expect_peek(Token::RParen) {
            return None;
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }
        self.next_token();

        let mut arms = Vec::new();
        let mut default = None;

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            if self.current_token_is(Token::Case) {
                self.next_token();
                let value = self.parse_expression(Precedence::Lowest)?;
                if !self.expect_peek(Token::LBrace) {
                    return None;
                }
                let body = self.parse_block_statement();
                // parse_block_statement leaves cur_token at RBrace; advance past it
                self.next_token();
                arms.push(SwitchArm {
                    value,
                    body,
                    span: SourceSpan::default(),
                });
            } else if self.current_token_is(Token::Default) {
                if !self.expect_peek(Token::LBrace) {
                    return None;
                }
                default = Some(self.parse_block_statement());
                self.next_token();
            } else {
                // Unexpected token, break out
                self.push_error(format!("الرمز غير متوقع في اختر: {:?}", self.cur_token));
                break;
            }
        }

        // Expect closing brace
        if !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            self.expect_peek(Token::RBrace);
        }
        // AO-SWITCH-TAIL-STATEMENT-01 — `اختر` used to advance past its own
        // closing brace here. Every other block-bodied statement (`اذاء`,
        // `ردّد`, `لنفعل`, …) leaves `cur_token` AT the closing brace and lets
        // the enclosing loop consume it (`parse_block_statement`,
        // `parse_program` both call `next_token()` after a parsed statement).
        // Because the switch ate the brace *and* the loop advanced again, the
        // first token of the statement following a switch was skipped —
        // measured on the bare parser with
        // `اختر (…) { حالة 1 {…} افتراضي {…} } اطبع("بعد")`: the tail statement
        // came back as an `ExpressionStatement` whose token is `)`, i.e. the
        // call `اطبع` was deleted and only the grouped string remained, with no
        // parse error and exit code 0 on both compiler routes. Silent source
        // deletion is what SH-UNIFICATION-01 forbids, so the brace is now left
        // for the caller.
        Some(Box::new(SwitchStatement {
            span: SourceSpan::default(),
            token,
            discriminant,
            arms,
            default,
        }))
    }

    fn parse_unsafe_block_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(UnsafeBlockStatement {
            span: SourceSpan::default(),
            token,
            body,
        }))
    }

    fn parse_input_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let variable = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        if !self.expect_peek(Token::RParen) {
            return None;
        }

        Some(Box::new(InputStatement {
            span: SourceSpan::default(),
            token,
            variable,
        }))
    }

    fn parse_extern_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        // Optional 'Function' keyword: خارجي دالة اسم(...)
        if self.peek_token_is(Token::Function) {
            self.next_token();
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        let params = self.parse_function_parameters();
        let mut parameters = Vec::new();
        let mut parameter_types = Vec::new();

        for p in params {
            parameters.push(p.name);
            if let Some(ty) = p.param_type {
                parameter_types.push(ty);
            } else {
                parameter_types.push(Identifier {
                    span: SourceSpan::default(),
                    token: Token::Identifier("عدد".to_string()),
                    value: "عدد".to_string(),
                });
            }
        }

        let mut return_type = None;
        if self.peek_token_is(Token::Arrow) || self.peek_token_is(Token::As) {
            self.next_token();
            self.next_token();
            // Keep the full type spelling: `-> مؤشر<نقطه>` names a pointee,
            // and consuming only the base identifier would leave `<نقطه>` for
            // the statement parser (it then expected `{` and found `دالة`).
            if !matches!(self.cur_token, Token::EOF | Token::Arrow | Token::As)
                && !Self::identifier_value_from_token(&self.cur_token).is_empty()
            {
                return_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: self.parse_type_name(),
                });
            } else {
                self.push_error(format!(
                    "خطأ: نتوقع اسم النوع بعد '->'، ولكن وجدنا: {:?}",
                    self.cur_token
                ));
            }
        }

        Some(Box::new(ExternStatement {
            span: SourceSpan::default(),
            token,
            name,
            parameters,
            parameter_types,
            return_type,
            is_inline: false,
        }))
    }

    fn parse_function_statement(
        &mut self,
        is_public: bool,
        is_async: bool,
    ) -> Option<Box<dyn Statement>> {
        let start = self.cur_token_start;
        let token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: self.cur_span(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        let type_params = self.parse_type_params_list();

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        let parameters = self.parse_function_parameters();

        let mut return_type = None;
        if self.peek_token_is(Token::As) || self.peek_token_is(Token::Arrow) {
            // 'كـ' or '->'
            self.next_token();
            let is_mut_ref = self.peek_token_is(Token::MutRef);
            let is_ref = is_mut_ref || self.peek_token_is(Token::Ampersand);
            if is_mut_ref {
                self.next_token(); // consume &م
            } else if self.peek_token_is(Token::Ampersand) {
                self.next_token(); // consume &
            }
            // Check for &م (lexer splits into Ampersand + Identifier("م"))
            let is_ampersand_meem = is_ref
                && !is_mut_ref
                && matches!(&self.peek_token, Token::Identifier(s) if s == "م" || s == "متحرك");
            if is_ampersand_meem {
                self.next_token(); // consume م
                if self.expect_peek_identifier() {
                    let inner = self.parse_type_name();
                    let type_value = format!("&متحرك {}", inner);
                    return_type = Some(Identifier {
                        span: self.cur_span(),
                        token: self.cur_token.clone(),
                        value: type_value,
                    });
                }
            } else if self.expect_peek_identifier() {
                let type_value = if is_mut_ref {
                    format!("&متحرك {}", self.parse_type_name())
                } else if is_ref {
                    format!("&{}", self.parse_type_name())
                } else {
                    self.parse_type_name()
                };
                return_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: type_value,
                });
            }
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(FunctionStatement {
            span: self.span_between(start),
            token,
            name,
            parameters,
            return_type,
            body,
            type_params,
            where_clause: None,
            is_inline: false,
            is_public,
            is_async,
        }))
    }

    fn parse_print_statement(&mut self) -> Option<Box<dyn Statement>> {
        let start = self.cur_token_start;
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        self.next_token();
        let expression = self.parse_expression(Precedence::Lowest)?;

        if !self.expect_peek(Token::RParen) {
            return None;
        }

        // Don't advance here - the caller will handle it

        Some(Box::new(PrintStatement {
            span: self.span_between(start),
            token,
            expression,
        }))
    }

    fn parse_reference_expression(&mut self) -> Option<Box<dyn Expression>> {
        let start = self.cur_token_start;
        let token = self.cur_token.clone();
        self.next_token();
        // Check for mutable reference: &mut or &متحرك
        // Note: the lexer already produces Token::MutRef for &mut/&متحرك,
        // but we keep this as a fallback for edge cases.
        if matches!(&self.cur_token, Token::Identifier(s) if s == "mut" || s == "متحرك") {
            self.next_token();
            let expr = self.parse_expression(Precedence::Prefix)?;
            return Some(Box::new(ReferenceExpression {
                span: self.span_between(start),
                token,
                expression: expr,
                is_mutable: true,
            }));
        }
        let expr = self.parse_expression(Precedence::Prefix)?;
        Some(Box::new(ReferenceExpression {
            span: self.span_between(start),
            token,
            expression: expr,
            is_mutable: false,
        }))
    }

    fn parse_mut_reference_expression(&mut self) -> Option<Box<dyn Expression>> {
        let start = self.cur_token_start;
        let token = self.cur_token.clone();
        self.next_token();
        let expr = self.parse_expression(Precedence::Prefix)?;
        Some(Box::new(ReferenceExpression {
            span: self.span_between(start),
            token,
            expression: expr,
            is_mutable: true,
        }))
    }

    fn parse_closure_literal(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let is_move = matches!(token, Token::Move);

        if is_move {
            self.next_token();
        }

        // Expect pipe `|` to start closure params
        if !self.current_token_is(Token::Pipe) {
            if !self.expect_peek(Token::Pipe) {
                return None;
            }
        }

        let mut parameters = Vec::new();

        // Advance past the opening pipe
        if self.current_token_is(Token::Pipe) {
            self.next_token();
        }

        // Parse parameters if we encounter an identifier/type (not immediately closing pipe)
        while !self.current_token_is(Token::Pipe)
            && !self.current_token_is(Token::EOF)
            && !self.peek_token_is(Token::LBrace)
        {
            let param = Identifier {
                span: SourceSpan::default(),
                token: self.cur_token.clone(),
                value: Parser::identifier_value_from_token(&self.cur_token),
            };
            parameters.push(param);
            self.next_token();
            if self.current_token_is(Token::Comma) {
                self.next_token(); // consume comma and move to next parameter
            }
        }

        // Close pipe (may already be at cur_token)
        if !self.current_token_is(Token::Pipe) {
            if !self.expect_peek(Token::Pipe) {
                return None;
            }
        }
        self.next_token();

        // Optional return type
        let mut return_type = None;
        if self.peek_token_is(Token::Arrow) || self.peek_token_is(Token::As) {
            self.next_token();
            self.next_token();
            // Keep the full type spelling: `-> مؤشر<نقطه>` names a pointee,
            // and consuming only the base identifier would leave `<نقطه>` for
            // the statement parser (it then expected `{` and found `دالة`).
            if !matches!(self.cur_token, Token::EOF | Token::Arrow | Token::As)
                && !Self::identifier_value_from_token(&self.cur_token).is_empty()
            {
                return_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: self.parse_type_name(),
                });
            } else {
                self.push_error(format!(
                    "خطأ: نتوقع اسم النوع بعد '->'، ولكن وجدنا: {:?}",
                    self.cur_token
                ));
            }
        }

        // Expect body (may already be at LBrace)
        if !self.current_token_is(Token::LBrace) {
            if !self.expect_peek(Token::LBrace) {
                return None;
            }
        }
        let body = self.parse_block_statement();

        Some(Box::new(ClosureLiteral {
            span: SourceSpan::default(),
            token,
            parameters,
            return_type,
            body,
            is_move,
            captures: std::cell::RefCell::new(Vec::new()),
        }))
    }

    fn parse_expression(&mut self, precedence: Precedence) -> Option<Box<dyn Expression>> {
        let expr_start = self.cur_token_start;
        // Prefix parsers
        let mut left_exp = match &self.cur_token {
            Token::Identifier(val) => Some(Box::new(Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: val.clone(),
            }) as Box<dyn Expression>),
            Token::Number(val) => Some(Box::new(IntegerLiteral {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: *val,
            }) as Box<dyn Expression>),
            Token::Float(val) => Some(Box::new(FloatLiteral {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: *val,
            }) as Box<dyn Expression>),
            Token::StringLiteral(val) => Some(Box::new(StringLiteral {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: val.clone(),
            }) as Box<dyn Expression>),
            Token::True | Token::False => self.parse_boolean(),
            Token::Bang | Token::Minus | Token::Not | Token::Tilde | Token::Asterisk => {
                self.parse_prefix_expression()
            }
            Token::LParen => self.parse_grouped_expression(),
            Token::If => self.parse_if_expression(),
            Token::While => self.parse_while_expression(),
            Token::Repeat => self.parse_repeat_expression(),
            Token::Function => self.parse_function_literal(),
            Token::Await => self.parse_await_expression(),
            Token::LBracket => self.parse_array_literal(),
            Token::Match => self.parse_match_expression(),
            Token::Try => self.parse_try_expression(),
            Token::Throw => self.parse_throw_expression(),
            Token::Type(val) => Some(Box::new(Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: val.clone(),
            }) as Box<dyn Expression>),
            Token::Null => Some(Box::new(NullExpression {
                span: self.cur_span(),
                token: self.cur_token.clone(),
            }) as Box<dyn Expression>),
            Token::None => {
                let expr = Box::new(NoneExpression {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                }) as Box<dyn Expression>;
                Some(expr)
            }
            Token::Some => self.parse_some_expression(),
            Token::Ampersand => self.parse_reference_expression(),
            Token::MutRef => self.parse_mut_reference_expression(),
            Token::Pipe => {
                // Check if this is closure syntax: |params| { body }
                // At prefix level, | always starts a closure (empty || or |param|)
                if self.peek_nth_is_identifier(1) || self.peek_token_is(Token::Pipe) {
                    self.parse_closure_literal()
                } else {
                    // Otherwise, treat as identifier (for bitwise OR operator)
                    Some(Box::new(Identifier {
                        span: self.cur_span(),
                        token: self.cur_token.clone(),
                        value: "|".to_string(),
                    }) as Box<dyn Expression>)
                }
            }
            Token::Move => self.parse_closure_literal(),
            Token::Arrow => Some(Box::new(Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: "->".to_string(),
            }) as Box<dyn Expression>),
            Token::Semicolon => None, // skip - handled as statement separator
            Token::As | Token::For | Token::From | Token::To | Token::Else | Token::ElseIf => {
                Some(Box::new(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                }) as Box<dyn Expression>)
            }
            Token::LBrace => {
                // LBrace at expression level is NOT a valid prefix.
                // Blocks are handled at the statement level, not here.
                // If we get here, something is wrong - return None
                self.push_error(format!(
                    "Unexpected LBrace at expression level at {:?}",
                    self.cur_token
                ));
                None
            }
            Token::Illegal(_) => {
                // M1/E10002: a lexer-rejected character is a syntax error with
                // a stable identity and a real position (token start).
                self.push_illegal_token();
                None
            }
            _ => {
                self.push_error(format!(
                    "لا يوجد معرب بادئ للرمز {:?} في السطر (pos:{})",
                    self.cur_token, self.token_pos
                ));
                None
            }
        };

        // Struct literals follow an identifier with {
        // But NOT if we are parsing a condition (where { starts the block)
        let can_be_struct_literal = !self.in_condition && self.peek_token_is(Token::LBrace);

        while self.peek_token != Token::EOF
            && (precedence < self.peek_precedence() || can_be_struct_literal)
        {
            let next_is_infix = matches!(
                self.peek_token,
                Token::Plus
                    | Token::Minus
                    | Token::Slash
                    | Token::Asterisk
                    | Token::Modulo
                    | Token::Ampersand
                    | Token::Pipe
                    | Token::Caret
                    | Token::Shl
                    | Token::Shr
                    | Token::Eq
                    | Token::NotEq
                    | Token::Lt
                    | Token::Gt
                    | Token::LtEq
                    | Token::GtEq
                    | Token::Assign
                    | Token::And
                    | Token::Or
                    | Token::LBracket
                    | Token::Dot
                    | Token::DoubleColon
                    | Token::As
                    | Token::AsUnsafe
            );

            let next_is_call = self.peek_token_is(Token::LParen);

            // Check for struct literal: identifier followed by {
            // Only when it's a valid type name (not a keyword/statement)
            let is_struct_literal: bool = if can_be_struct_literal {
                if let Some(ref left) = left_exp {
                    if let Some(id) = left.as_any().downcast_ref::<Identifier>() {
                        !self.is_keyword(&id.value)
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };

            if is_struct_literal {
                // This is a struct literal like "Type { ... }"

                // Extract the type name
                let struct_type = left_exp
                    .as_ref()
                    .expect("[ICE-023] INV-P1 violated: struct literal without left expression")
                    .as_any()
                    .downcast_ref::<Identifier>()
                    .expect("[ICE-023] INV-P1 violated: struct literal type is not an Identifier")
                    .clone();

                // Advance past the identifier and the {
                self.next_token(); // now at {
                self.next_token(); // now at first field or }

                // Parse struct fields
                let mut fields = Vec::new();
                while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
                    if Self::is_field_name_token(&self.cur_token) {
                        let field_name_str = Parser::identifier_value_from_token(&self.cur_token);
                        let field_name = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: field_name_str,
                        };

                        // Advance to colon
                        if !self.expect_peek(Token::Slice) {
                            break;
                        }

                        // Advance to field value
                        self.next_token();
                        let field_value = match self.parse_expression(Precedence::Lowest) {
                            Some(v) => v,
                            None => break,
                        };

                        fields.push(StructFieldValue {
                            span: SourceSpan::default(),
                            name: field_name,
                            value: field_value,
                        });

                        // Advance to comma or RBrace
                        if self.peek_token_is(Token::Comma) {
                            self.next_token(); // at comma
                            self.next_token(); // move past comma to next field/RBrace
                        } else {
                            // If no comma, we might be at RBrace.
                            // Loop handles RBrace check, so just advance to it?
                            // No, parse_expression leaves us at the last token of value.
                            // So we need to move to the next thing (which should be RBrace)
                            self.next_token();
                        }
                    } else {
                        break;
                    }
                }

                // After the loop, we should be at RBrace.
                // WE DO NOT advance past it, the caller/loop will handle it.
                if !self.current_token_is(Token::RBrace) {
                    self.push_error(format!(
                        "خطأ: نتوقع '}}' لإغلاق الهيكل، لكن وجدنا: {:?} (pos:{})",
                        self.cur_token, self.token_pos
                    ));
                }

                // A real span, not `default()`: the move-fact authority keys each
                // literal's transfer fact by this span (same requirement as
                // `parse_array_literal`). With one shared default span, the
                // first struct literal's fact answered for every later literal:
                // a nested field literal's fact was served to the outer
                // call-argument literal, emitting a `Move` at a site with no
                // carrier record (false-Move rejection on a legal program).
                let span = self.span_between(expr_start);
                left_exp = Some(Box::new(StructLiteral {
                    span,
                    token: Token::Struct,
                    struct_type: struct_type,
                    fields,
                }));
                continue;
            }
            if !next_is_infix && !next_is_call {
                return left_exp;
            }

            // CONTRACT-134 / E10005: a prefix-only operator that begins a NEW
            // LINE never continues this expression. `*س = 3` then `*س = 4` is
            // two stores; reading the second `*` as a multiplication swallowed
            // the second store with no diagnostic at all. `*`, `!` and `~` have
            // no infix meaning, so the boundary is exact — `-` is deliberately
            // not included (genuine continuation on a wrapped line).
            if self.peek_token_line > self.cur_token_line
                && matches!(
                    self.peek_token,
                    Token::Asterisk | Token::Bang | Token::Tilde
                )
            {
                return left_exp;
            }

            self.next_token();

            if let Some(left) = left_exp {
                if self.current_token_is(Token::LParen) {
                    left_exp = self.parse_call_expression(left, expr_start);
                } else if self.current_token_is(Token::LBracket) {
                    left_exp = self.parse_index_expression(left, expr_start);
                } else if self.current_token_is(Token::Dot) {
                    left_exp = self.parse_field_access(left, expr_start);
                } else if self.current_token_is(Token::DoubleColon) {
                    // Turbofish: foo::<type>(args)
                    if self.peek_token_is(Token::Lt) {
                        // parse_turbofish_call expects cur_token = <, which is the peek_token
                        // Don't call next_token again — parse_turbofish_call starts with self.next_token()
                        left_exp = self.parse_turbofish_call(left, expr_start);
                    } else {
                        left_exp = self.parse_field_access(left, expr_start);
                    }
                } else {
                    left_exp = self.parse_infix_expression(left, expr_start);
                }
            } else {
                return None;
            }
        }

        left_exp
    }

    fn parse_prefix_expression(&mut self) -> Option<Box<dyn Expression>> {
        let start = self.cur_token_start;
        let token = self.cur_token.clone();
        let operator = match &token {
            Token::Bang | Token::Not => String::from("!"),
            Token::Minus => String::from("-"),
            Token::Tilde => String::from("~"),
            Token::Asterisk => String::from("*"),
            _ => String::from(""),
        };

        self.next_token();

        Some(Box::new(PrefixExpression {
            span: self.span_between(start),
            token,
            operator,
            right: self
                .parse_expression(Precedence::Prefix)
                .unwrap_or(Box::new(IntegerLiteral {
                    span: SourceSpan::default(),
                    token: Token::Number(0),
                    value: 0,
                })),
        }))
    }

    fn parse_infix_expression(
        &mut self,
        left: Box<dyn Expression>,
        start: usize,
    ) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        // Handle cast expressions specially
        if self.current_token_is(Token::As) || self.current_token_is(Token::AsUnsafe) {
            let is_unsafe = self.current_token_is(Token::AsUnsafe);

            // Advance past the As/AsUnsafe token
            self.next_token();

            // Parse the target type (an identifier, or a primitive type keyword
            // such as `عدد` that the lexer emits as `Token::Type`). A generic
            // spelling like `مؤشر<نقطه>` carries its pointee, so the target must
            // go through `parse_type_name`; consuming only the base identifier
            // would leave `<نقطه>` to the expression parser.
            let target_type = match &self.cur_token {
                Token::Identifier(_) | Token::Type(_) => Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: self.parse_type_name(),
                },
                _ => {
                    self.push_error(format!(
                        "خطأ: نتوقع اسم النوع بعد 'كـ'، ولكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    return None;
                }
            };

            return Some(Box::new(CastExpression {
                span: self.span_between(start),
                token,
                expression: left,
                target_type,
                is_unsafe,
            }));
        }

        // Handle regular infix operators
        let operator = match &token {
            Token::Plus => String::from("+"),
            Token::Minus => String::from("-"),
            Token::Asterisk => String::from("*"),
            Token::Slash => String::from("/"),
            Token::Modulo => String::from("%"),
            Token::Eq => String::from("=="),
            Token::NotEq => String::from("!="),
            Token::Lt => String::from("<"),
            Token::Gt => String::from(">"),
            Token::LtEq => String::from("<="),
            Token::GtEq => String::from(">="),
            Token::Assign => String::from("="),
            Token::And => String::from("و"),
            Token::Or => String::from("أو"),
            Token::Ampersand => String::from("&"),
            Token::Pipe => String::from("|"),
            Token::Caret => String::from("^"),
            Token::Shl => String::from("<<"),
            Token::Shr => String::from(">>"),
            _ => String::from(""),
        };

        let precedence = self.cur_precedence();
        self.next_token();

        Some(Box::new(InfixExpression {
            span: self.span_between(start),
            token,
            left,
            operator,
            right: self
                .parse_expression(precedence)
                .unwrap_or(Box::new(IntegerLiteral {
                    span: SourceSpan::default(),
                    token: Token::Number(0),
                    value: 0,
                })),
        }))
    }

    fn parse_boolean(&mut self) -> Option<Box<dyn Expression>> {
        let val = self.cur_token == Token::True;
        Some(Box::new(BooleanLiteral {
            span: self.cur_span(),
            token: self.cur_token.clone(),
            value: val,
        }))
    }

    fn parse_grouped_expression(&mut self) -> Option<Box<dyn Expression>> {
        self.next_token();

        let expression = self.parse_expression(Precedence::Lowest);

        if !self.expect_peek(Token::RParen) {
            return None;
        }

        expression
    }

    fn parse_some_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        self.next_token();
        if !self.current_token_is(Token::LParen) {
            self.push_error(format!("توقع ( بعد بعض لكن وجدنا {:?}", self.cur_token));
            return None;
        }
        self.next_token();
        let value = match self.parse_expression(Precedence::Lowest) {
            Some(v) => v,
            None => return None,
        };
        let span = self.cur_span();
        // Parser contract: expression parsers leave cur ON their terminating
        // token; the enclosing argument-list/statement advances. The value
        // parser consumes every token it owns, so the Some's own `)` is always
        // the NEXT token regardless of how the value ends (a plain `بعض(1)`,
        // a call `بعض(نجاح(1))`, or a nested `بعض(بعض(3))`). Advancing exactly
        // one `)` lands cur on OUR terminator — never PAST it (that would eat
        // the caller's `)` when the Some is a call argument, e.g.
        // `نجاح(بعض(1))`, leaving the argument list scanning into EOF).
        if !self.expect_peek(Token::RParen) {
            return None;
        }
        Some(Box::new(SomeExpression { token, value, span }) as Box<dyn Expression>)
    }

    fn parse_if_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        if self.current_token_is(Token::Var) || self.current_token_is(Token::Let) {
            self.next_token(); // advance past 'دع' / 'متغير' to pattern
            let pattern = match self.parse_match_pattern() {
                Some(p) => p,
                None => return None,
            };
            if !self.expect_peek(Token::Assign) {
                return None;
            }
            self.next_token(); // advance past '=' to initializer
            self.in_condition = true;
            let initializer = match self.parse_expression(Precedence::Lowest) {
                Some(i) => i,
                None => {
                    self.in_condition = false;
                    return None;
                }
            };
            self.in_condition = false;
            if !self.expect_peek(Token::LBrace) {
                return None;
            }
            let consequence = self.parse_block_statement();
            let mut alternative = None;
            if self.peek_token_is(Token::Else) || self.peek_token_is(Token::ElseIf) {
                self.next_token();
                if self.current_token_is(Token::Else) {
                    self.next_token();
                }
                if self.current_token_is(Token::If) || self.current_token_is(Token::ElseIf) {
                    if let Some(else_if) = self.parse_if_expression() {
                        alternative = Some(Box::new(ExpressionStatement {
                            span: SourceSpan::default(),
                            token: Token::If,
                            expression: Some(else_if),
                        }) as Box<dyn Statement>);
                    }
                } else if self.current_token_is(Token::LBrace) {
                    alternative =
                        Some(Box::new(self.parse_block_statement()) as Box<dyn Statement>);
                } else {
                    self.push_error(format!(
                        "خطأ: بعد 'والا' نتوقع '{{' أو 'اذا' ولكن وجدنا: {:?}",
                        self.cur_token
                    ));
                }
            }
            return Some(Box::new(IfLetExpression {
                span: SourceSpan::default(),
                token,
                pattern,
                initializer,
                consequence,
                alternative,
            }));
        }

        self.in_condition = true;
        let condition = self.parse_expression(Precedence::Lowest);
        self.in_condition = false;

        let condition = match condition {
            Some(c) => c,
            None => return None,
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let consequence = self.parse_block_statement();

        let mut alternative = None;

        // Check for else - after parse_block_statement, cur_token is RBrace
        if self.peek_token_is(Token::Else) || self.peek_token_is(Token::ElseIf) {
            self.next_token(); // consume RBrace, move to Else/ElseIf
            if self.current_token_is(Token::Else) {
                self.next_token(); // consume Else, move to If or LBrace
            }

            if self.current_token_is(Token::If) || self.current_token_is(Token::ElseIf) {
                if let Some(else_if) = self.parse_if_expression() {
                    alternative = Some(Box::new(ExpressionStatement {
                        span: SourceSpan::default(),
                        token: Token::If,
                        expression: Some(else_if),
                    }) as Box<dyn Statement>);
                }
            } else if self.current_token_is(Token::LBrace) {
                alternative = Some(Box::new(self.parse_block_statement()) as Box<dyn Statement>);
            } else {
                self.push_error(format!(
                    "خطأ: بعد 'والا' نتوقع '{{' أو 'اذا' ولكن وجدنا: {:?}",
                    self.cur_token
                ));
            }
        }

        Some(Box::new(IfExpression {
            span: SourceSpan::default(),
            token,
            condition,
            consequence,
            alternative,
        }))
    }

    fn parse_while_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        // قراءة شرط الحلقة (بينما س < 10)
        self.in_condition = true;
        let condition = self.parse_expression(Precedence::Lowest);
        self.in_condition = false;

        let condition = match condition {
            Some(c) => c,
            None => return None,
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(WhileExpression {
            span: SourceSpan::default(),
            token,
            condition,
            body,
        }))
    }

    fn parse_repeat_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        // قراءة عدد التكرار (كرر 5)
        self.in_condition = true;
        let count = self.parse_expression(Precedence::Lowest);
        self.in_condition = false;

        let count = match count {
            Some(c) => c,
            None => return None,
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(RepeatExpression {
            span: SourceSpan::default(),
            token,
            count,
            body,
        }))
    }

    fn parse_block_statement(&mut self) -> BlockStatement {
        let mut block = BlockStatement {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            statements: Vec::new(),
        };
        let block_start = self.cur_token_start;
        // Captured before the body is consumed: D-1 anchors the diagnostic at
        // the opening brace, not at EOF where the loop discovers the problem.
        let block_line = self.cur_token_line;
        let block_column = self.cur_token_column;

        self.next_token();

        let mut guard = ProgressGuard::new("parse_block_statement", self.token_pos);
        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            if let Some(stmt) = self.parse_statement() {
                block.statements.push(stmt);
                // Advance past the statement.
                // Block-based statements (If, For, While) leave cur_token at RBrace.
                // Simple statements (Var, Expression) leave cur_token at the last token.
                self.next_token();
            } else if !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
                // parse_statement returned None (e.g., unexpected token), advance to avoid loop
                self.next_token();
            }

            if !guard.tick(self) {
                break;
            }
        }

        // D-1 (approved 2026-11-05, contract R2 appendix E): an unclosed block
        // is a syntax error, not a silently accepted truncation. One diagnostic
        // per unclosed block, anchored at its opening `{`, recovery to EOF.
        if self.current_token_is(Token::EOF) {
            self.push_diagnostic_at(
                "E10003",
                "unclosed-block",
                "قوس إغلاق '}' مفقود للكتلة المفتوحة عند هذا الموضع".to_string(),
                block_start,
                block_start.saturating_add(1),
                block_line,
                block_column,
            );
        }

        // Consuming the closing brace is now handled by the caller/loop
        if !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // We stopped early due to some error, but we should be at RBrace
        }

        block.span = SourceSpan::new(
            self._file_id,
            BytePos::from_u32(block_start as u32),
            BytePos::from_u32(self.cur_token_end as u32),
        );

        block
    }

    fn parse_function_literal(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        let params = self.parse_function_parameters();
        // For function literals, we only need parameter names (Vec<Identifier>)
        let parameters: Vec<Identifier> = params.into_iter().map(|p| p.name).collect();

        let mut return_type = None;
        if self.peek_token_is(Token::As) || self.peek_token_is(Token::Arrow) {
            self.next_token();
            if self.expect_peek_identifier() {
                return_type = Some(Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                });
            }
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(FunctionLiteral {
            span: SourceSpan::default(),
            token,
            parameters,
            body,
            return_type,
        }))
    }

    fn parse_await_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        let value = self.parse_expression(Precedence::Lowest)?;

        Some(Box::new(AwaitExpression {
            span: SourceSpan::default(),
            token,
            value,
        }))
    }

    fn parse_function_parameters(&mut self) -> Vec<FunctionParameter> {
        let mut parameters = Vec::new();

        if self.peek_token_is(Token::RParen) {
            self.next_token();
            return parameters;
        }

        self.next_token();

        parameters.push(self.parse_function_parameter());

        while self.peek_token_is(Token::Comma) {
            self.next_token();
            self.next_token();
            parameters.push(self.parse_function_parameter());
        }

        if !self.expect_peek(Token::RParen) {
            return Vec::new();
        }

        parameters
    }

    fn parse_function_parameter(&mut self) -> FunctionParameter {
        let start = self.cur_token_start;
        let is_mut_ref = self.current_token_is(Token::MutRef);
        let is_ref = is_mut_ref || self.current_token_is(Token::Ampersand);
        let is_receiver_prefix = is_ref || self.current_token_is(Token::Ampersand);

        let name = if is_receiver_prefix {
            self.next_token();
            // next token should be the parameter name (ذات, self, etc.)
            if !matches!(self.cur_token, Token::Identifier(_)) {
                self.push_error(format!(
                    "خطأ: نتوقع اسم المعامل بعد '&', ولكن وجدنا: {:?}",
                    self.cur_token
                ));
                return FunctionParameter {
                    span: SourceSpan::default(),
                    name: Identifier {
                        span: SourceSpan::default(),
                        token: Token::Identifier("".to_string()),
                        value: "".to_string(),
                    },
                    param_type: None,
                };
            }
            let param_name = Parser::identifier_value_from_token(&self.cur_token);
            let mut name = Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: param_name.clone(),
            };
            // Mark receiver in token by wrapping the token info
            name
        } else {
            Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: Parser::identifier_value_from_token(&self.cur_token),
            }
        };

        // Preserve the receiver's `&` / `&mut` prefix. The old parser consumed
        // it to obtain the identifier (`ذات`) and then discarded it, causing
        // `extract_receiver_from_params` to classify an explicitly borrowed
        // receiver as `SelfValue`.
        let mut param_type = if is_receiver_prefix {
            let marker = if is_mut_ref { "&mut" } else { "&" };
            Some(Identifier {
                span: name.span,
                token: Token::Identifier(marker.to_string()),
                value: marker.to_string(),
            })
        } else {
            None
        };
        if self.peek_token_is(Token::Slice) {
            // ':'
            self.next_token();
            let type_is_mut_ref = self.peek_token_is(Token::MutRef);
            let type_is_ref = type_is_mut_ref || self.peek_token_is(Token::Ampersand);
            if type_is_mut_ref {
                self.next_token();
                if !self.expect_peek_identifier() {
                    return FunctionParameter {
                        span: SourceSpan::default(),
                        name,
                        param_type,
                    };
                }
                let inner = self.parse_type_name();
                let type_value = format!("&متحرك {}", inner);
                param_type = Some(Identifier {
                    span: self.cur_span(),
                    token: self.cur_token.clone(),
                    value: type_value,
                });
            } else if type_is_ref {
                self.next_token();
                let is_meem =
                    matches!(&self.peek_token, Token::Identifier(s) if s == "م" || s == "متحرك");
                if is_meem {
                    self.next_token();
                    if !self.expect_peek_identifier() {
                        return FunctionParameter {
                            span: SourceSpan::default(),
                            name,
                            param_type,
                        };
                    }
                    let inner = self.parse_type_name();
                    let type_value = format!("&متحرك {}", inner);
                    param_type = Some(Identifier {
                        span: self.cur_span(),
                        token: self.cur_token.clone(),
                        value: type_value,
                    });
                } else {
                    if !self.expect_peek_identifier() {
                        return FunctionParameter {
                            span: SourceSpan::default(),
                            name,
                            param_type,
                        };
                    }
                    let inner = self.parse_type_name();
                    let type_value = format!("&{}", inner);
                    param_type = Some(Identifier {
                        span: self.cur_span(),
                        token: self.cur_token.clone(),
                        value: type_value,
                    });
                }
            } else {
                // Handle dyn Trait or regular type
                let is_dyn = self.peek_token_is(Token::Dyn);
                if is_dyn || !Self::identifier_value_from_token(&self.peek_token).is_empty() {
                    self.next_token();
                    let type_value = if is_dyn {
                        // dyn Trait syntax
                        if !self.expect_peek_identifier() {
                            return FunctionParameter {
                                span: SourceSpan::default(),
                                name,
                                param_type,
                            };
                        }
                        let trait_name = Parser::identifier_value_from_token(&self.cur_token);
                        format!("dyn {}", trait_name)
                    } else {
                        // Regular type
                        self.parse_type_name()
                    };
                    param_type = Some(Identifier {
                        span: self.cur_span(),
                        token: self.cur_token.clone(),
                        value: type_value,
                    });
                }
            }
        }

        FunctionParameter {
            span: self.span_between(start),
            name,
            param_type,
        }
    }

    fn parse_call_expression(
        &mut self,
        function: Box<dyn Expression>,
        start: usize,
    ) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let arguments = self.parse_call_arguments();

        Some(Box::new(CallExpression {
            span: self.span_between(start),
            token,
            function,
            arguments,
            generic_args: vec![],
        }))
    }

    /// Parse explicit generic type arguments after `::` turbofish: `foo::<عدد, نص>(x, y)`.
    /// Called when `::` is cur_token and `<` is peek_token.
    fn parse_turbofish_call(
        &mut self,
        function: Box<dyn Expression>,
        start: usize,
    ) -> Option<Box<dyn Expression>> {
        // Current state: cur_token = ::, peek_token = <
        // Skip the :: and <
        self.next_token(); // cur = <,  peek = first_type_arg
        self.next_token(); // cur = first_type_arg, peek = next (or , or >)
        let mut generic_args = Vec::new();
        loop {
            // Accept any type-name token (Identifier, or a Type/other keyword that
            // names a builtin like `عدد`), exactly like parse_type_name does via
            // identifier_value_from_token. Previously only Token::Identifier was
            // accepted, which rejected canonical primitives such as ::<عدد>.
            match self.cur_token {
                Token::Identifier(_) | Token::Type(_) => {
                    generic_args.push(Parser::identifier_value_from_token(&self.cur_token));
                }
                Token::Number(_) => {
                    generic_args.push(match &self.cur_token {
                        Token::Number(ref n) => n.to_string(),
                        _ => unreachable!(),
                    });
                }
                _ => {
                    self.push_error(format!(
                        "خطأ: نتوقع اسم نوع في معامل النوع العام، لكن وجدنا {:?}",
                        self.cur_token
                    ));
                    return None;
                }
            }
            if self.peek_token_is(Token::Comma) {
                self.next_token(); // consume comma
                self.next_token(); // advance past comma to next arg
                continue;
            }
            if self.peek_token_is(Token::Gt) {
                self.next_token(); // consume >
                break;
            }
            self.push_error(format!(
                "خطأ: نتوقع '>' لإغلاق معاملات النوع العام، لكن وجدنا {:?}",
                self.peek_token
            ));
            return None;
        }
        // The loop broke with cur ON the closing `>`. Advance once so cur lands on
        // the `(` that opens the argument list (peek = first arg or `)`), which is
        // exactly the contract parse_call_expression relies on. Without this, the
        // first argument would be mis-parsed as a parenthesized `(expr)` group that
        // also swallows the call's own closing `)`.
        self.next_token(); // cur = (, peek = first_arg (or ))
                           // Now parse the call arguments ( )
        let token = self.cur_token.clone();
        let arguments = self.parse_call_arguments();
        Some(Box::new(CallExpression {
            span: self.span_between(start),
            token,
            function,
            arguments,
            generic_args,
        }))
    }

    fn parse_call_arguments(&mut self) -> Vec<Box<dyn Expression>> {
        let mut args = Vec::new();

        if self.peek_token_is(Token::RParen) {
            self.next_token();
            return args;
        }

        self.next_token();

        if let Some(expr) = self.parse_expression(Precedence::Lowest) {
            args.push(expr);
        }

        while self.peek_token_is(Token::Comma) {
            self.next_token();
            self.next_token();

            if let Some(expr) = self.parse_expression(Precedence::Lowest) {
                args.push(expr);
            }
        }

        if !self.expect_peek(Token::RParen) {
            return Vec::new();
        }

        args
    }

    fn peek_precedence(&self) -> Precedence {
        Self::token_precedence(&self.peek_token)
    }

    /// CONTRACT-134 / E10005: true when the PEEK token is a prefix-only
    /// operator that can only START an expression, never continue the previous
    /// one. `*س = 3` followed by `*س = 4` is two statements; the parser used to
    /// read the second `*` as a multiplication and silently swallow the store.
    ///
    /// Only prefix-only tokens are listed. `-` is excluded: `أ = ب` then
    /// `-ج` on the next line is genuine subtraction far more often than a
    /// missing separator.
    fn is_statement_start_after_expression(&self) -> bool {
        matches!(
            self.peek_token,
            Token::Asterisk | Token::Bang | Token::Tilde
        )
    }

    fn cur_precedence(&self) -> Precedence {
        Self::token_precedence(&self.cur_token)
    }

    fn token_precedence(token: &Token) -> Precedence {
        match token {
            Token::Assign => Precedence::Equals, // We treat assignment as lowest infix
            Token::Eq | Token::NotEq => Precedence::Equals,
            Token::Lt | Token::Gt | Token::LtEq | Token::GtEq => Precedence::LessGreater,
            Token::And => Precedence::And,
            Token::Or => Precedence::Or,
            Token::Ampersand => Precedence::BitwiseAnd,
            Token::Pipe => Precedence::BitwiseOr,
            Token::Caret => Precedence::BitwiseXor,
            Token::Plus | Token::Minus => Precedence::Sum,
            Token::Slash | Token::Asterisk | Token::Modulo => Precedence::Product,
            Token::Shl | Token::Shr => Precedence::Shift,
            Token::LParen => Precedence::Call,
            Token::As | Token::AsUnsafe => Precedence::Cast,
            Token::LBracket => Precedence::Index,
            Token::Dot => Precedence::Dot,
            Token::DoubleColon => Precedence::Dot,
            Token::LBrace => Precedence::Lowest,
            _ => Precedence::Lowest,
        }
    }

    #[allow(dead_code)]
    fn current_token_is(&self, t: Token) -> bool {
        self.cur_token == t
    }

    fn peek_token_is(&self, t: Token) -> bool {
        std::mem::discriminant(&self.peek_token) == std::mem::discriminant(&t)
    }

    /// Check if an identifier value is a keyword (not a valid type/struct name)
    fn is_keyword(&self, ident: &str) -> bool {
        matches!(
            ident,
            // Keywords that start statements (normalized)
            "اذا" | "والا" | "طالما" | "بينما" | "ل" | "لكل" | 
            "اطبع" | "ارجع" | "طابق" | "هيكل" | "نوع" | "متغير" | "داله" | 
            "كرر" | "جرب" | "التقط" | "رم" | "خارجي" | "عام" | "صفه" | "صنف" |
            // Other keywords
            "صحيح" | "خطا" | "ليس" | "و" | "او" | "من" | "الي" | "تزامني" | "انتظر" | "استورد"
        )
    }

    fn expect_peek(&mut self, t: Token) -> bool {
        if self.peek_token_is(t.clone()) {
            self.next_token();
            true
        } else {
            self.peek_error(t);
            false
        }
    }

    fn expect_peek_identifier(&mut self) -> bool {
        if !self.peek_token_is(Token::EOF)
            && !Self::identifier_value_from_token(&self.peek_token).is_empty()
        {
            self.next_token();
            true
        } else {
            self.push_error(format!(
                "الرمز المتوقع هو (اسم متغير)، لكن وجدنا: {:?} (pos:{})",
                self.peek_token, self.token_pos
            ));
            false
        }
    }

    /// Returns the name-string for tokens that can serve as identifiers in certain contexts
    /// (e.g., function names inside traits/impls, field names in structs).
    ///
    /// This is NOT "every real Identifier" — it is the set of tokens the language allows to
    /// behave as names. Keywords like `اطبع` (Print), `صحيح` (True), `فارغ` (Null) etc. are
    /// included because Shahin permits keyword-words as identifiers in specific positions.
    ///
    /// If you add a new keyword variant to `Token`, consider whether it should also be
    /// accepted as an identifier-name here and in `expect_peek_identifier`.
    fn identifier_value_from_token(token: &Token) -> String {
        match token {
            Token::Identifier(val) => val.clone(),
            Token::Type(val) => val.clone(),
            Token::As => "ك".to_string(),
            Token::True => "صحيح".to_string(),
            Token::False => "خطأ".to_string(),
            Token::For => "لكل".to_string(),
            Token::From => "من".to_string(),
            Token::To => "الى".to_string(),
            Token::Print => "اطبع".to_string(),
            Token::Null => "فارغ".to_string(),
            Token::Some => "بعض".to_string(),
            Token::None => "لا_شئ".to_string(),
            Token::Public => "عام".to_string(),
            Token::Async => "تزامني".to_string(),
            Token::ElseIf => "غير_اذا".to_string(),
            Token::Else => "غير".to_string(),
            Token::Extern => "خارجي".to_string(),
            Token::Struct => "هيكل".to_string(),
            Token::Enum => "نوع".to_string(),
            Token::Function => "دالة".to_string(),
            Token::Return => "ارجع".to_string(),
            Token::If => "اذا".to_string(),
            Token::While => "بينما".to_string(),
            Token::Repeat => "كرر".to_string(),
            Token::Import => "استورد".to_string(),
            Token::Var => "متغير".to_string(),
            Token::Const => "ثابت".to_string(),
            Token::Match => "طابق".to_string(),
            Token::Switch => "اختر".to_string(),
            Token::Case => "حالة".to_string(),
            Token::Default => "افتراضي".to_string(),
            Token::Try => "جرب".to_string(),
            Token::Catch => "التقط".to_string(),
            Token::Throw => "رم".to_string(),
            Token::Break => "اكسر".to_string(),
            Token::Continue => "اكمل".to_string(),
            Token::Impl => "تنفيذ".to_string(),
            Token::ImplTrait => "تطبيق".to_string(),
            Token::Trait => "صفة".to_string(),
            Token::TypeAlias => "صنف".to_string(),
            Token::Closure => "غلاق".to_string(),
            Token::Move => "نقل".to_string(),
            Token::Unsafe => "غير_امن".to_string(),
            Token::Input => "ادخل".to_string(),
            Token::And => "و".to_string(),
            Token::Or => "او".to_string(),
            Token::Not => "ليس".to_string(),
            _ => String::from(""),
        }
    }

    /// Parse a complete type name, including compound types like `مصفوفة[عدد]` and trait objects like `dyn Trait`
    ///
    /// C2 (D3): items inside `[...]` are captured as their FULL token text (not just
    /// identifiers/numbers), so a const size expression like `مصفوفة[عدد, 2+3]` survives
    /// as `مصفوفة<عدد, 2+3>`. Bracket depth is tracked so nested generics split on the
    /// correct comma; the entire bracket group is consumed (never left partially).
    fn parse_type_name(&mut self) -> String {
        // Check for trait object syntax: dyn Trait
        // Note: dyn may have been consumed by the caller, so we check current token
        let base = Parser::identifier_value_from_token(&self.cur_token);

        // Generic type arguments may appear in two notations:
        //   `مصفوفة[عدد, 2+3]`  (bracket form, primitive array sugar)
        //   `خيار<عدد>`          (angle-bracket form, generic types)
        // Both are normalized to `<...>` in the captured annotation string.
        let open_bracket = self.peek_token_is(Token::LBracket);
        let open_angle = self.peek_token_is(Token::Lt);
        if open_bracket || open_angle {
            self.next_token(); // advance past base to LBracket/Lt
            self.next_token(); // advance past LBracket/Lt to first item
            let mut parts = Vec::new();
            let mut current = String::new();
            let mut depth = 0u32;
            // Track bracket nesting separately so a `>>` sign inside a bracket
            // const-expression (e.g. `مصفوفة[عدد، 1 >> 2]`) is kept as TEXT,
            // while the same `>>` in generic-argument (angle) position is
            // treated as two closing angle brackets for nested generics.
            let mut bracket_nesting = 0u32;
            // Collect every comma-separated item inside [...]/<...> as its raw token text.
            loop {
                match self.cur_token {
                    Token::RBracket if depth == 0 && open_bracket => break,
                    Token::Gt if depth == 0 && open_angle => break,
                    Token::LBracket => {
                        depth += 1;
                        bracket_nesting += 1;
                        current.push('[');
                    }
                    Token::Lt => {
                        depth += 1;
                        current.push('<');
                    }
                    Token::RBracket => {
                        depth = depth.saturating_sub(1);
                        if bracket_nesting > 0 {
                            bracket_nesting -= 1;
                        }
                        current.push(']');
                    }
                    Token::Gt => {
                        depth = depth.saturating_sub(1);
                        current.push('>');
                    }
                    Token::Comma if depth == 0 => {
                        parts.push(current.trim().to_string());
                        current = String::new();
                    }
                    Token::Shr if open_angle && bracket_nesting == 0 && depth >= 1 => {
                        // `>>` is two adjacent `>`. Each closes one open `<` level:
                        // the first half closes the innermost level (pushed into the
                        // captured text); the second either closes the next level or
                        // IS the outermost closer — the lafter is re-created by the
                        // `format!("{}<{}>", ..)` below, so it is NOT pushed here.
                        // If a closer still follows (e.g. `>>>`), fall through and
                        // advance so the ordinary Gt arms finish the type, keeping
                        // `cur` on the LAST token of the type (parser contract).
                        let mut half = 0;
                        while half < 2 && depth > 0 {
                            depth -= 1;
                            current.push('>');
                            half += 1;
                        }
                        if depth == 0 && !matches!(self.peek_token, Token::Gt | Token::Shr) {
                            break;
                        }
                    }
                    Token::EOF => {
                        self.push_error(format!(
                            "خطأ: نوع غير مكتمل — الرمز المتوقع (>) لكن وجدنا نهاية الملف (pos:{})",
                            self.token_pos
                        ));
                        return base;
                    }
                    ref tok => current.push_str(&tok.clone().into_string()),
                }
                self.next_token();
            }
            // At the closing bracket (depth 0): stop with cur ON it.
            // Contract: parse_type_name leaves cur on the LAST token of the type
            // (matching the bare-identifier path), so callers that advance once
            // (parse_program, struct-field loops) land on the following token
            // instead of skipping it. Advancing past here silently
            // swallowed the next statement's keyword after a value-less
            // annotated var (`متغير أ: مصفوفة[عدد, حجم]`).
            if !current.trim().is_empty() {
                parts.push(current.trim().to_string());
            }
            if parts.is_empty() {
                return base;
            }
            return format!("{}<{}>", base, parts.join(", "));
        }
        base
    }

    fn expect_peek_string_literal(&mut self) -> bool {
        if let Token::StringLiteral(_) = self.peek_token {
            self.next_token();
            true
        } else {
            self.push_error(format!(
                "الرمز المتوقع هو (نص)، لكن وجدنا: {:?}",
                self.peek_token
            ));
            false
        }
    }

    fn peek_error(&mut self, t: Token) {
        let msg = format!(
            "خطأ: كنا نتوقع الرمز {:?} لكننا وجدنا {:?} (pos:{})",
            t, self.peek_token, self.token_pos
        );
        self.push_error(msg);
    }

    fn parse_array_literal(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let start = self.cur_token_start;
        let elements = self.parse_expression_list(Token::RBracket);
        // A real span, not `default()`: the move-fact authority keys each
        // literal's transfer fact by this span, so two literals sharing one
        // default span made the second fact unrecorded (`contains_key` guard)
        // and both carriers resolve to the first fact (event↔execution 1:1
        // violated → false-Move rejection on a legal program).
        let span = self.span_between(start);
        Some(Box::new(ArrayLiteral {
            span,
            token,
            elements,
        }))
    }

    fn parse_expression_list(&mut self, end: Token) -> Vec<Box<dyn Expression>> {
        let mut list = Vec::new();

        if self.peek_token_is(end.clone()) {
            self.next_token();
            return list;
        }

        self.next_token();
        if let Some(expr) = self.parse_expression(Precedence::Lowest) {
            list.push(expr);
        }

        while self.peek_token_is(Token::Comma) {
            self.next_token();
            self.next_token();
            if let Some(expr) = self.parse_expression(Precedence::Lowest) {
                list.push(expr);
            }
        }

        if !self.expect_peek(end) {
            return Vec::new();
        }

        list
    }

    fn parse_index_expression(
        &mut self,
        left: Box<dyn Expression>,
        start: usize,
    ) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        // Check if this is a slice expression (contains Colon)
        // Parse first expression to get the start index or check for colon
        if self.current_token_is(Token::Slice) {
            // This is a slice like [:end] or [start:end]
            // start is None in this case
            self.next_token(); // Move past the colon
            let end = self.parse_expression(Precedence::Lowest)?;

            if !self.expect_peek(Token::RBracket) {
                return None;
            }

            Some(Box::new(SliceExpression {
                span: self.span_between(start),
                token,
                array: left,
                start: None,
                end: Some(end),
            }))
        } else {
            // Try to parse as index or slice
            let start_index = self.parse_expression(Precedence::Lowest)?;

            if self.current_token_is(Token::Slice) {
                // This is a slice: [start:end] or [start:]
                self.next_token(); // Move past the colon

                let end = if self.current_token_is(Token::RBracket) {
                    // Slice to end: [start:]
                    None
                } else {
                    // Slice with end: [start:end]
                    Some(self.parse_expression(Precedence::Lowest)?)
                };

                if !self.expect_peek(Token::RBracket) {
                    return None;
                }

                Some(Box::new(SliceExpression {
                    span: self.span_between(start),
                    token,
                    array: left,
                    start: Some(start_index),
                    end,
                }))
            } else {
                // This is a regular index: [index]
                if !self.expect_peek(Token::RBracket) {
                    return None;
                }

                Some(Box::new(IndexExpression {
                    span: self.span_between(start),
                    token,
                    left,
                    index: start_index,
                }))
            }
        }
    }

    fn parse_field_access(
        &mut self,
        left: Box<dyn Expression>,
        start: usize,
    ) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        let field_value = Parser::identifier_value_from_token(&self.cur_token);
        if !field_value.is_empty() {
            let field = Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: field_value,
            };

            // Check if it's a method call: obj.method(args)
            if self.peek_token_is(Token::LParen) {
                self.next_token();
                let arguments = self.parse_call_arguments();
                return Some(Box::new(MethodCall {
                    span: self.span_between(start),
                    token,
                    object: left,
                    method: field,
                    arguments,
                }));
            }
            // Always return FieldAccess for obj.field / Type.Variant
            // Disambiguation happens in the semantic analyzer
            Some(Box::new(FieldAccess {
                span: self.span_between(start),
                token,
                object: left,
                field,
            }))
        } else {
            self.push_error(format!(
                "كنا نتوقع اسم الحقل، لكن وجدنا: {:?}",
                self.cur_token
            ));
            None
        }
    }

    fn parse_for_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'لكل' / 'for'

        if self.peek_token_is(Token::LParen) {
            // C-style for loop: for (init; cond; update) { body }
            self.next_token(); // consume (
            self.next_token(); // advance past (

            // Parse init (optional statement)
            let init = if self.current_token_is(Token::Semicolon) {
                None
            } else {
                self.parse_statement()
            };

            if !self.current_token_is(Token::Semicolon) {
                self.expect_peek(Token::Semicolon);
            }
            self.next_token(); // skip ;

            // Parse condition (optional expression)
            self.in_condition = true;
            let condition = if self.current_token_is(Token::Semicolon)
                || self.current_token_is(Token::RParen)
            {
                None
            } else {
                self.parse_expression(Precedence::Lowest)
            };
            self.in_condition = false;

            if !self.current_token_is(Token::Semicolon) && !self.current_token_is(Token::RParen) {
                self.expect_peek(Token::Semicolon);
                self.next_token(); // skip ;
            } else if self.current_token_is(Token::Semicolon) {
                self.next_token(); // skip ;
            }

            // Parse update (optional expression)
            let update = if self.current_token_is(Token::RParen) {
                None
            } else {
                self.parse_expression(Precedence::Lowest)
            };

            if !self.current_token_is(Token::RParen) {
                self.expect_peek(Token::RParen);
            }
            // We're now at RParen or past it; advance past it
            if self.current_token_is(Token::RParen) {
                // Need to advance to the next token (which should be LBrace)
            }

            if !self.expect_peek(Token::LBrace) {
                return None;
            }

            let body = self.parse_block_statement();

            Some(Box::new(CForStatement {
                span: SourceSpan::default(),
                token,
                init,
                condition,
                update,
                body,
            }))
        } else {
            // Shahin-style for loop: for var from start to end { body }
            if !self.expect_peek_identifier() {
                return None;
            }

            let variable = Identifier {
                span: SourceSpan::default(),
                token: self.cur_token.clone(),
                value: Parser::identifier_value_from_token(&self.cur_token),
            };

            // F2 (`AO-CORPUS-TRIAGE-01`): `لكل x في <collection>` -- collection
            // iteration -- is documented in `spec/02_syntax.md` as an UNSUPPORTED
            // draft, and `في` has no token. The loop head therefore degraded into an
            // expression and produced a CASCADE ("المتغير 'في' غير معرّف",
            // "المتغير 'x' غير معرّف", even a bogus ownership signature for
            // `'<collection> {  }'`), which read as "the compiler is broken" rather
            // than "this form is not implemented".
            //
            // Report it ONCE with the supported alternative, then consume the head
            // and the body so the rest of the file still parses (recovery, not a
            // parse stop).
            if let Token::Identifier(peek_name) = self.peek_token.clone() {
                if peek_name == "في" {
                    self.next_token(); // move onto `في`
                    self.push_error(format!(
                        "صيغة التكرار على مجموعة `لكل {} في <مجموعة>` غير مدعومة بعد؛ \
                         استخدم `لكل {} من 0 إلى <الطول>` مع الفهرسة",
                        variable.value, variable.value
                    ));
                    self.next_token(); // move past `في`, onto the collection expression
                    let _collection = self.parse_expression(Precedence::Lowest);
                    if self.peek_token_is(Token::LBrace) {
                        self.next_token();
                    }
                    let body = self.parse_block_statement();
                    // A zero-range placeholder: the statement has already been
                    // reported, and an empty range keeps downstream analysis inert
                    // instead of inventing an iteration.
                    let zero = Box::new(IntegerLiteral {
                        span: SourceSpan::default(),
                        token: Token::Number(0),
                        value: 0,
                    }) as Box<dyn Expression>;
                    return Some(Box::new(ForStatement {
                        span: SourceSpan::default(),
                        token,
                        variable,
                        start: zero.clone(),
                        end: zero,
                        body,
                    }));
                }
            }

            if !self.expect_peek(Token::From) {
                return None;
            }

            self.next_token();
            self.in_condition = true;
            let start = self.parse_expression(Precedence::Lowest)?;
            self.in_condition = false;

            if !self.expect_peek(Token::To) {
                return None;
            }

            self.next_token();
            self.in_condition = true;
            let end = self.parse_expression(Precedence::Lowest)?;
            self.in_condition = false;

            if !self.expect_peek(Token::LBrace) {
                return None;
            }

            let body = self.parse_block_statement();

            Some(Box::new(ForStatement {
                span: SourceSpan::default(),
                token,
                variable,
                start,
                end,
                body,
            }))
        }
    }

    // ==================== Struct Parsing ====================

    fn parse_struct_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'هيكل'

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        let type_params = self.parse_type_params_list();

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        self.next_token(); // skip opening brace

        let mut fields = Vec::new();
        let mut methods: Vec<Box<dyn Statement>> = Vec::new();

        let mut guard = ProgressGuard::new("parse_struct_statement", self.token_pos);
        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Handle optional visibility modifier before field/method
            let mut is_public = false;
            if self.current_token_is(Token::Public) && !self.peek_token_is(Token::Slice) {
                is_public = true;
                self.next_token();
            }

            // Check if this is a method (دالة or غير متزامن دالة)
            let is_method = self.current_token_is(Token::Function)
                || (self.current_token_is(Token::Async) && self.peek_token_is(Token::Function));

            if is_method {
                let mut is_async = false;
                if self.current_token_is(Token::Async) {
                    is_async = true;
                    self.next_token(); // consume غير متزامن
                }
                // Parse function, then convert to StructMethod
                if let Some(func_stmt) = self.parse_function_statement(is_public, is_async) {
                    if let Some(func) = func_stmt.as_any().downcast_ref::<FunctionStatement>() {
                        let receiver = Self::extract_receiver_from_params(&func.parameters);
                        let clean_params: Vec<FunctionParameter> = func
                            .parameters
                            .iter()
                            .filter(|p| !matches!(p.name.value.as_str(), "ذات" | "self" | "هذا"))
                            .cloned()
                            .collect();
                        methods.push(Box::new(StructMethod {
                            name: func.name.clone(),
                            parameters: clean_params,
                            return_type: func.return_type.clone(),
                            body: func.body.clone(),
                            receiver,
                            is_public,
                            is_async,
                            span: func.span.clone(),
                        }));
                    } else {
                        methods.push(Box::new(StructMethod {
                            name: Identifier {
                                span: SourceSpan::default(),
                                token: Token::Function,
                                value: "طريقة".to_string(),
                            },
                            parameters: vec![],
                            return_type: None,
                            body: BlockStatement {
                                token: Token::LBrace,
                                statements: vec![],
                                span: SourceSpan::default(),
                            },
                            receiver: None,
                            is_public,
                            is_async,
                            span: SourceSpan::default(),
                        }));
                    }
                    // Advance past method body closing brace so loop can continue
                    if self.current_token_is(Token::RBrace) {
                        self.next_token();
                    }
                } else {
                    self.next_token();
                }
            } else if Self::is_field_name_token(&self.cur_token) {
                let field_name = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };

                self.next_token();
                if !self.current_token_is(Token::Slice) {
                    break;
                }

                self.next_token();
                let is_mut_ref = self.current_token_is(Token::MutRef);
                let is_ref = is_mut_ref || self.current_token_is(Token::Ampersand);
                if is_mut_ref {
                    self.next_token();
                } else if self.current_token_is(Token::Ampersand) {
                    self.next_token();
                }
                let is_ampersand_meem = is_ref
                    && !is_mut_ref
                    && matches!(&self.cur_token, Token::Identifier(s) if s == "م" || s == "متحرك");
                let type_value = if is_ampersand_meem {
                    self.next_token();
                    format!("&متحرك {}", self.parse_type_name())
                } else if is_mut_ref {
                    format!("&متحرك {}", self.parse_type_name())
                } else if is_ref {
                    format!("&{}", self.parse_type_name())
                } else {
                    self.parse_type_name()
                };
                let field_type = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: type_value,
                };

                fields.push(StructField {
                    span: SourceSpan::default(),
                    name: field_name,
                    field_type,
                });

                self.next_token();
                if self.current_token_is(Token::Comma) {
                    self.next_token();
                }
            } else {
                break;
            }
        }

        if !self.current_token_is(Token::RBrace) {
            self.push_error(format!(
                "خطأ: نتوقع '}}' لإغلاق الهيكل، لكن وجدنا: {:?}",
                self.cur_token
            ));
        }

        Some(Box::new(StructStatement {
            span: SourceSpan::default(),
            token,
            name,
            fields,
            methods,
            type_params,
            is_public: false,
            where_clause: None,
        }))
    }

    fn extract_receiver_from_params(params: &[FunctionParameter]) -> Option<Receiver> {
        if params.is_empty() {
            return None;
        }
        let first = &params[0];
        let name = first.name.value.as_str();
        if name == "ذات" || name == "self" {
            if let Some(param_type) = &first.param_type {
                let pt = param_type.value.as_str();
                if pt.starts_with("&متحرك") || pt.starts_with("&mut") {
                    return Some(Receiver::SelfMutRef);
                } else if pt.starts_with("&") {
                    return Some(Receiver::SelfRef);
                }
            }
            return Some(Receiver::SelfValue);
        }
        None
    }

    fn parse_struct_fields(&mut self) -> Vec<StructField> {
        let mut fields = Vec::new();

        // Skip the opening brace
        self.next_token();

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Handle optional visibility modifier (عام/Public) BEFORE the field name.
            // عام can also be a field name: if followed by ':' it's a field name,
            // otherwise it's a visibility modifier.
            if self.current_token_is(Token::Public) && !self.peek_token_is(Token::Slice) {
                self.next_token(); // consume عام as visibility modifier
            }
            // Parse field name - cur_token should be the field name
            if Self::is_field_name_token(&self.cur_token) {
                // We have a field name, read it
                let field_name = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };

                // Advance to and check for colon
                self.next_token();
                if !self.current_token_is(Token::Slice) {
                    break;
                }

                // Advance to field type
                self.next_token();
                let is_mut_ref = self.current_token_is(Token::MutRef);
                let is_ref = is_mut_ref || self.current_token_is(Token::Ampersand);
                if is_mut_ref {
                    self.next_token();
                } else if self.current_token_is(Token::Ampersand) {
                    self.next_token();
                }
                // Check for &م (lexer splits into Ampersand + Identifier("م"))
                let is_ampersand_meem = is_ref
                    && !is_mut_ref
                    && matches!(&self.cur_token, Token::Identifier(s) if s == "م" || s == "متحرك");
                let type_value = if is_ampersand_meem {
                    self.next_token();
                    format!("&متحرك {}", self.parse_type_name())
                } else if is_mut_ref {
                    format!("&متحرك {}", self.parse_type_name())
                } else if is_ref {
                    format!("&{}", self.parse_type_name())
                } else {
                    self.parse_type_name()
                };
                let field_type = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: type_value,
                };

                fields.push(StructField {
                    span: SourceSpan::default(),
                    name: field_name,
                    field_type,
                });

                // Advance to next token (could be comma or RBrace)
                self.next_token();

                // If we hit a comma, skip it and advance to next field
                if self.current_token_is(Token::Comma) {
                    self.next_token();
                }
                // Now cur_token should be the next field name or RBrace
            } else {
                break;
            }
        }

        // We're now at RBrace (closing brace) - leave it for the caller to handle
        fields
    }

    // ==================== Impl Block Parsing ====================

    fn parse_impl_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'implements' or 'تنفيذ'

        // Skip the 'implements' keyword and expect struct name
        if !self.expect_peek_identifier() {
            self.push_error(format!(
                "كنا نتوقع اسم الهيكل، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        let struct_name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        // Expect opening brace
        if !self.expect_peek(Token::LBrace) {
            self.push_error(format!(
                "كنا نتوقع '{{' بعد اسم الهيكل، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        // Parse methods
        let mut methods = Vec::new();
        self.next_token(); // Move past the brace

        let mut guard = ProgressGuard::new("parse_impl_statement", self.token_pos);
        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Look for function definition
            let mut is_public = false;
            let mut is_async = false;

            if self.current_token_is(Token::Public) {
                is_public = true;
                self.next_token();
            }
            if self.current_token_is(Token::Async) {
                is_async = true;
                self.next_token();
            }

            if self.current_token_is(Token::Function) {
                if let Some(func_stmt) = self.parse_function_statement(is_public, is_async) {
                    methods.push(func_stmt);
                } else {
                    self.next_token();
                }
            } else if self.current_token_is(Token::TypeAlias) {
                let token = self.cur_token.clone();
                if !self.expect_peek_identifier() {
                    self.push_error(format!(
                        "كنا نتوقع اسم النوع المرتبط، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                let at_name = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };
                if !self.expect_peek(Token::Assign) {
                    self.push_error(format!(
                        "كنا نتوقع '=' بعد اسم النوع المرتبط، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                if !self.expect_peek_identifier() {
                    self.push_error(format!(
                        "كنا نتوقع النوع المطابق، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                let at_type = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };
                methods.push(Box::new(TraitAssociatedType {
                    span: SourceSpan::default(),
                    token,
                    name: at_name,
                    bounds: vec![],
                    underlying_type: Some(at_type),
                }));
                self.next_token();
            } else {
                // Skip unknown tokens
                self.next_token();
            }

            if !guard.tick(self) {
                break;
            }
        }

        if !self.current_token_is(Token::RBrace) && !self.expect_peek(Token::RBrace) {
            self.push_error(format!(
                "كنا نتوقع '}}' بعد_methods، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        Some(Box::new(ImplStatement {
            span: SourceSpan::default(),
            token,
            struct_name,
            methods,
        }))
    }

    fn parse_impl_trait_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'تطبيق'

        // I9.3 (D1): optional explicit generic params: تطبيق<ت> ... / تطبيق<ت: قائمة + نسخ> ...
        // (peek-based: returns empty vec without consuming when the next token is not `<`)
        let type_params = self.parse_type_params_list();

        // I9.3.2.2 (F5): Check if parse_type_params_list encountered errors (e.g., comma in bounds)
        // If there were errors, fail the impl statement parsing
        let had_parse_errors = self
            .errors
            .iter()
            .any(|e| e.contains("فاصل") || e.contains("قيود"));
        if had_parse_errors {
            return None;
        }

        if !self.expect_peek_identifier() {
            self.push_error(format!(
                "كنا نتوقع اسم السمة، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        let trait_name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        self.next_token();

        if !self.current_token_is(Token::For)
            && !self.current_token_is(Token::Identifier("لـ".to_string()))
        {
            self.push_error(format!(
                "كنا نتوقع 'لـ' أو 'لِ' بعد اسم السمة، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        self.next_token();

        if !matches!(self.cur_token, Token::Identifier(_) | Token::Type(_)) {
            self.push_error(format!(
                "كنا نتوقع اسم الهيكل، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        let struct_name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        // I9.3: full impl target pattern (e.g. `ت`, `مصفوفة[ت]`, `عدد`).
        // parse_type_name reads from the current identifier and handles optional `[...]`.
        let target_pattern = self.parse_type_name();

        if !self.expect_peek(Token::LBrace) {
            self.push_error(format!(
                "كنا نتوقع '{{' بعد اسم الهيكل، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        let mut methods = Vec::new();
        self.next_token();

        let mut guard = ProgressGuard::new("parse_impl_trait_statement", self.token_pos);
        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            let mut is_public = false;
            let mut is_async = false;

            if self.current_token_is(Token::Public) {
                is_public = true;
                self.next_token();
            }
            if self.current_token_is(Token::Async) {
                is_async = true;
                self.next_token();
            }

            if self.current_token_is(Token::Function) {
                if let Some(func_stmt) = self.parse_function_statement(is_public, is_async) {
                    methods.push(func_stmt);
                } else {
                    self.next_token();
                }
            } else if self.current_token_is(Token::TypeAlias) {
                let token = self.cur_token.clone();
                if !self.expect_peek_identifier() {
                    self.push_error(format!(
                        "كنا نتوقع اسم النوع المرتبط، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                let at_name = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };
                if !self.expect_peek(Token::Assign) {
                    self.push_error(format!(
                        "كنا نتوقع '=' بعد اسم النوع المرتبط، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                if !self.expect_peek_identifier() {
                    self.push_error(format!(
                        "كنا نتوقع النوع المطابق، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                let at_type = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };
                methods.push(Box::new(TraitAssociatedType {
                    span: SourceSpan::default(),
                    token,
                    name: at_name,
                    bounds: vec![],
                    underlying_type: Some(at_type),
                }));
                self.next_token();
            } else {
                self.next_token();
            }

            if !guard.tick(self) {
                break;
            }
        }

        if !self.current_token_is(Token::RBrace) && !self.expect_peek(Token::RBrace) {
            self.push_error(format!(
                "كنا نتوقع '}}' بعد_المحتوى، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        Some(Box::new(ImplTraitStatement {
            span: SourceSpan::default(),
            token,
            trait_name,
            struct_name,
            type_params,
            target_pattern,
            methods,
        }))
    }

    // ==================== Enum Parsing ====================

    fn parse_enum_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'نوع'
        let start = self.cur_token_start;

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: self.cur_span(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        let type_params = self.parse_type_params_list();

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let variants = self.parse_enum_variants();

        if !self.current_token_is(Token::RBrace) {
            self.push_error(format!("خطأ: نتوقع '}}' لكن وجدنا: {:?}", self.cur_token));
            return None;
        }

        Some(Box::new(EnumStatement {
            span: self.span_between(start),
            token,
            name,
            variants,
            type_params,
            is_public: false,
        }))
    }

    fn parse_enum_variants(&mut self) -> Vec<EnumVariant> {
        let mut variants = Vec::new();

        // Skip the opening brace
        self.next_token();

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Parse variant name (cur_token should already be the variant name)
            if !matches!(
                self.cur_token,
                Token::Identifier(_)
                    | Token::Type(_)
                    | Token::Null
                    | Token::True
                    | Token::False
                    | Token::As
                    | Token::For
                    | Token::From
                    | Token::To
            ) {
                break;
            }

            let variant_start = self.cur_token_start;
            let variant_name = Identifier {
                span: self.cur_span(),
                token: self.cur_token.clone(),
                value: Parser::identifier_value_from_token(&self.cur_token),
            };

            // Check for associated data (optional): (Type) or (name: Type, ...)
            let mut fields = Vec::new();
            let mut associated_type = None;
            if self.peek_token_is(Token::LParen) {
                self.next_token(); // skip (
                self.next_token(); // move to first token inside
                                   // Check if this is a named field (followed by :)
                if self.peek_token_is(Token::Slice) {
                    // Parse named fields: name: Type, name: Type, ...
                    loop {
                        let field_name = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: Parser::identifier_value_from_token(&self.cur_token),
                        };
                        if !self.expect_peek(Token::Slice) {
                            break;
                        }
                        self.next_token(); // skip past :
                        let field_type = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: Parser::identifier_value_from_token(&self.cur_token),
                        };
                        fields.push(StructField {
                            span: SourceSpan::default(),
                            name: field_name,
                            field_type,
                        });
                        self.next_token(); // move past type
                        if self.current_token_is(Token::Comma) {
                            self.next_token(); // skip comma, advance to next field name
                        } else {
                            break;
                        }
                    }
                    // Should be at RParen now
                    if !self.current_token_is(Token::RParen) {
                        self.expect_peek(Token::RParen);
                    }
                } else if self.current_token_is(Token::RParen) {
                    // Empty tuple variant: ()
                    // fields remains empty
                } else {
                    // Parse unnamed fields or single type: (Type) or (Type1, Type2, ...)
                    let mut field_index = 0;
                    loop {
                        let type_name = Parser::identifier_value_from_token(&self.cur_token);
                        let field_name_str = format!("_field_{}", field_index);
                        let field_name = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: field_name_str,
                        };
                        let field_type = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: type_name,
                        };
                        fields.push(StructField {
                            span: SourceSpan::default(),
                            name: field_name,
                            field_type,
                        });
                        field_index += 1;
                        if self.peek_token_is(Token::Comma) {
                            self.next_token(); // skip comma
                            self.next_token(); // move to next type
                        } else {
                            break;
                        }
                    }
                    if self.current_token_is(Token::RParen) {
                        if fields.len() == 1 {
                            associated_type = Some(fields[0].field_type.clone());
                        }
                    } else {
                        self.expect_peek(Token::RParen);
                    }
                }
            }

            // Check for explicit discriminant (optional): = value
            let discriminant = if self.peek_token_is(Token::Assign) {
                self.next_token(); // skip past variant name to =
                self.next_token(); // skip past = to value
                self.parse_expression(Precedence::Lowest)
            } else {
                None
            };

            variants.push(EnumVariant {
                span: self.span_between(variant_start),
                name: variant_name,
                associated_type,
                fields,
                discriminant,
            });

            // Skip comma if present
            if self.peek_token_is(Token::Comma) {
                self.next_token();
            }

            self.next_token();
        }

        variants
    }

    // ==================== Match Expression Parsing ====================

    fn parse_match_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        self.next_token(); // Skip Match

        self.in_condition = true;
        let expression = self.parse_expression(Precedence::Lowest);
        self.in_condition = false;

        let expression = match expression {
            Some(e) => e,
            None => return None,
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let mut arms = Vec::new();
        self.next_token(); // Now at first pattern or }

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Skip optional pipe `|` before pattern (match pipe syntax)
            if self.current_token_is(Token::Pipe) {
                self.next_token();
            }

            // Pattern - we don't advance BEFORE calling parse_match_pattern
            let Some(pattern) = self.parse_match_pattern() else {
                self.next_token();
                continue;
            };

            // Skip optional pipe `|` after pattern (match pipe syntax)
            if self.peek_token_is(Token::Pipe) {
                self.next_token();
            }

            // After parse_match_pattern, cur_token is the pattern itself.
            // peek_token should be => or { (for pipe syntax |pattern| { ... })
            if self.peek_token_is(Token::FatArrow) {
                self.next_token(); // skip past pattern to =>
                self.next_token(); // skip past => to consequence
            } else if self.peek_token_is(Token::LBrace) {
                // Pipe syntax: |pattern| { ... } - advance past pipe/closing to LBrace
                self.next_token();
            } else {
                self.push_error(format!(
                    "خطأ: كنا نتوقع الرمز FatArrow لكننا وجدنا {:?}",
                    self.peek_token
                ));
                break;
            }

            // Consequence
            let consequence: Box<dyn Expression> = if self.current_token_is(Token::LBrace) {
                // Block as expression
                let block_token = self.cur_token.clone();
                let block = self.parse_block_statement();
                // parse_block_statement leaves us at RBrace.
                // We leave it there for consistency with other expression parsers.
                Box::new(BlockExpression {
                    token: block_token,
                    block,
                })
            } else if self.current_token_is(Token::Print) {
                let print_token = self.cur_token.clone();
                self.next_token(); // skip Print
                if self.current_token_is(Token::LParen) {
                    self.next_token(); // skip (
                    let arg = self
                        .parse_expression(Precedence::Lowest)
                        .unwrap_or(Box::new(IntegerLiteral {
                            span: SourceSpan::default(),
                            token: print_token.clone(),
                            value: 0,
                        }));
                    if self.peek_token_is(Token::RParen) {
                        self.next_token(); // Move to )
                    }
                    Box::new(CallExpression {
                        span: SourceSpan::default(),
                        token: print_token.clone(),
                        function: Box::new(Identifier {
                            span: SourceSpan::default(),
                            token: print_token,
                            value: "اطبع".to_string(),
                        }),
                        arguments: vec![arg],
                        generic_args: vec![],
                    })
                } else {
                    Box::new(Identifier {
                        span: SourceSpan::default(),
                        token: print_token,
                        value: "اطبع".to_string(),
                    })
                }
            } else {
                self.parse_expression(Precedence::Lowest)
                    .unwrap_or(Box::new(IntegerLiteral {
                        span: SourceSpan::default(),
                        token: self.cur_token.clone(),
                        value: 0,
                    }))
            };

            arms.push(MatchArm {
                span: SourceSpan::default(),
                pattern,
                consequence,
            });

            // After arm, check for comma at peek or cur
            if self.peek_token_is(Token::Comma) {
                self.next_token();
            }
            self.next_token();
        }

        Some(Box::new(MatchExpression {
            span: SourceSpan::default(),
            token,
            expression,
            arms,
        }))
    }

    // Parse a simple match pattern: integer, identifier, or underscore (as identifier).
    // R4-B: also enum patterns `تعداد::متغير` / `تعداد::متغير(روابط)` (and the
    // dot-separated form `تعداد.متغير` for compatibility with Pattern::string()).
    fn parse_match_pattern(&mut self) -> Option<Pattern> {
        let token = self.cur_token.clone();
        match &token {
            Token::Number(n) => Some(Pattern::IntLiteral(*n)),
            Token::StringLiteral(s) => Some(Pattern::StrLiteral(s.clone())),
            Token::Identifier(s) => {
                if s == "_" {
                    Some(Pattern::Wildcard)
                } else if self.peek_token_is(Token::DoubleColon) || self.peek_token_is(Token::Dot) {
                    let enum_name = s.clone();
                    self.next_token();
                    self.next_token();
                    let variant_name = match &self.cur_token {
                        Token::Identifier(v) => v.clone(),
                        _ => {
                            self.push_error(format!(
                                "خطأ: نتوقع اسم متغير التعداد بعد '::' لكننا وجدنا {:?}",
                                self.cur_token
                            ));
                            return None;
                        }
                    };
                    if self.peek_token_is(Token::LParen) {
                        self.next_token();
                        self.next_token();
                        let mut bindings = Vec::new();
                        while !self.current_token_is(Token::RParen)
                            && !self.current_token_is(Token::EOF)
                        {
                            if let Some(sub) = self.parse_match_pattern() {
                                bindings.push(sub.string());
                            } else {
                                self.push_error(format!(
                                    "خطأ: رابط غير صالح داخل نمط التعداد: {:?}",
                                    self.cur_token
                                ));
                                return None;
                            }
                            if self.peek_token_is(Token::Comma) {
                                self.next_token();
                            }
                            self.next_token();
                        }
                        Some(Pattern::EnumTuple {
                            enum_name,
                            variant: variant_name,
                            bindings,
                        })
                    } else {
                        Some(Pattern::EnumUnit {
                            enum_name,
                            variant: variant_name,
                        })
                    }
                } else if self.peek_token_is(Token::LParen) {
                    let variant_name = s.clone();
                    let enum_name = if variant_name == "نجاح" || variant_name == "فشل" {
                        "نتيجه".to_string()
                    } else if variant_name == "بعض" {
                        "خيار".to_string()
                    } else {
                        variant_name.clone()
                    };
                    self.next_token();
                    self.next_token();
                    let mut bindings = Vec::new();
                    while !self.current_token_is(Token::RParen)
                        && !self.current_token_is(Token::EOF)
                    {
                        if let Some(sub) = self.parse_match_pattern() {
                            bindings.push(sub.string());
                        } else {
                            self.push_error(format!(
                                "خطأ: رابط غير صالح داخل نمط التعداد {:?}: {:?}",
                                variant_name, self.cur_token
                            ));
                            return None;
                        }
                        if self.peek_token_is(Token::Comma) {
                            self.next_token();
                        }
                        self.next_token();
                    }
                    Some(Pattern::EnumTuple {
                        enum_name,
                        variant: variant_name,
                        bindings,
                    })
                } else {
                    Some(Pattern::Binding(s.clone()))
                }
            }
            Token::True => Some(Pattern::BoolLiteral(true)),
            Token::False => Some(Pattern::BoolLiteral(false)),
            Token::Some => {
                // بعض(绑定) → خيار::بعض pattern
                self.next_token(); // advance past Some to (
                if !self.current_token_is(Token::LParen) {
                    self.push_error(format!(
                        "توقع ( بعد بعض في النمط لكن وجدنا {:?}",
                        self.cur_token
                    ));
                    return None;
                }
                self.next_token(); // advance past ( to first binding
                let mut bindings = Vec::new();
                while !self.current_token_is(Token::RParen) && !self.current_token_is(Token::EOF) {
                    if let Some(sub) = self.parse_match_pattern() {
                        bindings.push(sub.string());
                    } else {
                        self.push_error(format!(
                            "خطأ: رابط غير صالح داخل بعض: {:?}",
                            self.cur_token
                        ));
                        return None;
                    }
                    if self.peek_token_is(Token::Comma) {
                        self.next_token();
                    }
                    self.next_token();
                }
                // cur_token is now RParen — same as existing EnumTuple handler
                Some(Pattern::EnumTuple {
                    enum_name: "خيار".to_string(),
                    variant: "بعض".to_string(),
                    bindings,
                })
            }
            Token::None => {
                // لا_شئ → خيار::لا_شئ pattern (no advance — caller handles it)
                Some(Pattern::EnumUnit {
                    enum_name: "خيار".to_string(),
                    variant: "لا_شئ".to_string(),
                })
            }
            _ => None,
        }
    }

    fn parse_try_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        // Parse try block - expecting { ... }
        // First, check that the next token is LBrace
        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        // Now advance past the Try token
        self.next_token();

        let try_block = self.parse_block_statement();

        // After parse_block_statement, cur_token is RBrace
        // Advance past RBrace to get to Catch
        self.next_token();

        // Now cur_token should be Catch - check that it is
        if !self.current_token_is(Token::Catch) {
            self.push_error(format!("Expected Catch but found {:?}", self.cur_token));
            return None;
        }

        // Move past Catch to get to LParen
        self.next_token();

        // Parse catch variable in parentheses: التقط(خطأ)
        if !self.current_token_is(Token::LParen) {
            self.push_error(format!("Expected LParen but found {:?}", self.cur_token));
            return None;
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let catch_var = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };
        if !self.expect_peek(Token::RParen) {
            return None;
        }

        // Parse catch block { ... }
        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let catch_block = self.parse_block_statement();

        Some(Box::new(TryCatchExpression {
            span: SourceSpan::default(),
            token,
            try_block,
            catch_var,
            catch_block,
        }))
    }

    fn parse_throw_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();

        // Parse the value to throw
        let value = self.parse_expression(Precedence::Lowest)?;

        Some(Box::new(ThrowExpression {
            span: SourceSpan::default(),
            token,
            value,
        }))
    }

    // ==================== Shaheen Enhancements ====================

    fn parse_type_alias_statement(&mut self, is_public: bool) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // Token::TypeAlias

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        if !self.expect_peek(Token::Assign) {
            return None;
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let underlying_type = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        Some(Box::new(TypeAliasStatement {
            span: SourceSpan::default(),
            token,
            name,
            underlying_type,
            is_public,
        }))
    }

    fn parse_trait_statement(&mut self, is_public: bool) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            span: SourceSpan::default(),
            token: self.cur_token.clone(),
            value: Parser::identifier_value_from_token(&self.cur_token),
        };

        // Parse super trait bounds: صفة <name>: <Super1> + <Super2> { }
        let mut bounds = Vec::new();
        if self.peek_token_is(Token::Slice) {
            self.next_token(); // consume ':'
            loop {
                if !self.expect_peek_identifier() {
                    break;
                }
                let super_name = Parser::identifier_value_from_token(&self.cur_token);
                bounds.push(TraitBound {
                    trait_name: super_name,
                    generic_args: vec![],
                });
                if self.peek_token_is(Token::Plus) {
                    self.next_token(); // consume '+'
                } else {
                    break;
                }
            }
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        self.next_token(); // Move past '{'

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            let mut is_async = false;

            if self.current_token_is(Token::Async) {
                is_async = true;
                self.next_token();
            }

            if self.current_token_is(Token::TypeAlias) {
                let token = self.cur_token.clone();
                if !self.expect_peek_identifier() {
                    self.push_error(format!(
                        "كنا نتوقع اسم النوع المرتبط، لكن وجدنا: {:?}",
                        self.cur_token
                    ));
                    break;
                }
                let at_name = Identifier {
                    span: SourceSpan::default(),
                    token: self.cur_token.clone(),
                    value: Parser::identifier_value_from_token(&self.cur_token),
                };
                let mut bounds = Vec::new();
                if self.peek_token_is(Token::Slice) {
                    self.next_token();
                    loop {
                        if !self.expect_peek_identifier() {
                            break;
                        }
                        let bound = Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: Parser::identifier_value_from_token(&self.cur_token),
                        };
                        bounds.push(bound);
                        if self.peek_token_is(Token::And) {
                            break;
                        }
                    }
                }
                let mut underlying_type = None;
                if self.peek_token_is(Token::Assign) {
                    self.next_token();
                    if self.expect_peek_identifier() {
                        underlying_type = Some(Identifier {
                            span: SourceSpan::default(),
                            token: self.cur_token.clone(),
                            value: Parser::identifier_value_from_token(&self.cur_token),
                        });
                    }
                }
                associated_types.push(TraitAssociatedType {
                    span: SourceSpan::default(),
                    token,
                    name: at_name,
                    bounds,
                    underlying_type,
                });
                // Advance past identifier to next token (should be ; or , or })
                self.next_token();
                // Consume semicolon if present
                if self.current_token_is(Token::Semicolon) {
                    self.next_token();
                }
                continue;
            }

            if !self.current_token_is(Token::Function) {
                self.push_error(format!(
                    "كنا نتوقع دالة في الصفة، لكن وجدنا: {:?}",
                    self.cur_token
                ));
                break;
            }

            if !self.expect_peek_identifier() {
                break;
            }

            let method_name = Identifier {
                span: SourceSpan::default(),
                token: self.cur_token.clone(),
                value: Parser::identifier_value_from_token(&self.cur_token),
            };

            if !self.expect_peek(Token::LParen) {
                break;
            }

            let parameters = self.parse_function_parameters();

            let mut return_type = None;
            if self.peek_token_is(Token::As) {
                self.next_token();
                if self.expect_peek_identifier() {
                    return_type = Some(Identifier {
                        span: SourceSpan::default(),
                        token: self.cur_token.clone(),
                        value: Parser::identifier_value_from_token(&self.cur_token),
                    });
                }
            }

            let has_body = self.peek_token_is(Token::LBrace);

            let (default_body, has_default_impl) = if has_body {
                self.next_token();
                let body = self.parse_block_statement();
                (Some(Box::new(body) as Box<dyn Statement>), true)
            } else {
                (None, false)
            };

            methods.push(TraitMethod {
                span: SourceSpan::default(),
                name: method_name,
                parameters,
                return_type,
                default_body,
                has_default_impl,
                is_async,
            });

            self.next_token();
        }

        if !self.current_token_is(Token::RBrace) {
            self.push_error(format!(
                "كنا نتوقع '}}' لإنهاء الصفة، لكن وجدنا: {:?}",
                self.cur_token
            ));
            return None;
        }

        Some(Box::new(TraitStatement {
            span: SourceSpan::default(),
            token,
            name,
            methods,
            associated_types,
            bounds,
            where_clause: None,
            nested_traits: vec![],
            is_public,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::source_manager::FileId;

    fn check_parser_errors(p: &Parser) {
        let errors = p.errors();
        if errors.is_empty() {
            return;
        }

        eprintln!("parser has {} errors", errors.len());
        for msg in errors {
            eprintln!("parser error: {}", msg);
        }
        panic!("parser had errors");
    }

    #[test]
    fn test_type_alias_statement() {
        let input = "صنف مجسم = كائن";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_public_type_alias_statement() {
        let input = "عام صنف مجسم = كائن";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_dyn_trait_syntax() {
        // Test dyn Trait syntax in type annotation
        let input = "متغير كائن: dyn قابل_للوصف = فارغ";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_dyn_trait_function_parameter() {
        // Test dyn Trait as function parameter
        let input = "دالة اطبع(كائن: dyn قابل_للوصف) { }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_trait_statement() {
        let input = "صفة الحيوان {
            دالة صوت() كـ نص
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_public_async_trait_statement() {
        let input = "عام تزامني صفة شبكة {
            تزامني دالة جلب() كـ نص
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_import_statement() {
        let input = "استورد \"المكتبه\"";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_async_function() {
        let input = "تزامني دالة جلب_بيانات() { }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_await_expression() {
        let input = "انتظر جلب_بيانات()";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_incomplete_var_statement_no_crash() {
        let input = "متغير س =";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        // Should not produce a VarStatement with None value (crashed before parser fix)
        // The incomplete statement is silently skipped
        assert_eq!(program.statements.len(), 0);
    }

    #[test]
    fn test_trait_with_associated_type() {
        let input = "صفة Iterator {
            صنف Item;
            دالة next() كـ Item
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
        if let Some(stmt) = program.statements.first() {
            if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
                assert_eq!(trait_stmt.associated_types.len(), 1);
                assert_eq!(trait_stmt.associated_types[0].name.value, "Item");
                assert!(trait_stmt.associated_types[0].underlying_type.is_none());
            } else {
                panic!("Expected TraitStatement");
            }
        }
    }

    #[test]
    fn test_trait_with_default_method() {
        let input = "صفة الحيوان {
            دالة صوت() كـ نص { رجع \"صوت\" }
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
        if let Some(stmt) = program.statements.first() {
            if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
                assert_eq!(trait_stmt.methods.len(), 1);
                assert!(trait_stmt.methods[0].has_default_impl);
                assert!(trait_stmt.methods[0].default_body.is_some());
            } else {
                panic!("Expected TraitStatement");
            }
        }
    }

    #[test]
    fn test_trait_with_super_trait() {
        let input = "صفة أ: ب {
            دالة صوت() كـ نص
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
        if let Some(stmt) = program.statements.first() {
            if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
                assert_eq!(trait_stmt.bounds.len(), 1);
                assert_eq!(trait_stmt.bounds[0].trait_name, "ب");
            } else {
                panic!("Expected TraitStatement");
            }
        }
    }

    #[test]
    fn test_trait_with_multiple_super_traits() {
        let input = "صفة أ: ب + ج {
            دالة صوت() كـ نص
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
        if let Some(stmt) = program.statements.first() {
            if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
                assert_eq!(trait_stmt.bounds.len(), 2);
                assert_eq!(trait_stmt.bounds[0].trait_name, "ب");
                assert_eq!(trait_stmt.bounds[1].trait_name, "ج");
            } else {
                panic!("Expected TraitStatement");
            }
        }
    }

    #[test]
    fn test_trait_without_super_trait_still_works() {
        let input = "صفة أ {
            دالة صوت() كـ نص
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
        if let Some(stmt) = program.statements.first() {
            if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
                assert_eq!(trait_stmt.bounds.len(), 0);
            } else {
                panic!("Expected TraitStatement");
            }
        }
    }

    #[test]
    fn test_impl_trait_with_associated_type() {
        let input = "تطبيق Iterator لـ MyStruct {
            صنف Item = عدد;
            دالة next() كـ عدد { رجع 0 }
        }";
        let l = Lexer::new(input);
        let mut _session = CompilerSession::default();
        let mut p = Parser::new(l, &mut _session, FileId::new());
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    #[ignore] // TODO: combined_self_host.sha has parser errors - fix before re-enabling
    fn test_self_host_trace() {
        let input = include_str!("../compiler/combined_self_host.sha");
        let l = Lexer::new(input);
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut p = Parser::new(l, &mut session, FileId::new());
        let program = p.parse_program();
        println!(
            "Parsed {} statements, {} errors",
            program.statements.len(),
            p.errors.len()
        );
        for (i, err) in p.errors.iter().enumerate() {
            println!("  ERR[{}]: {}", i, err);
        }
        for (i, stmt) in program.statements.iter().enumerate().take(60) {
            println!(
                "  STMT[{}]: {}",
                i,
                stmt.string().chars().take(60).collect::<String>()
            );
        }
        assert_eq!(
            p.errors.len(),
            0,
            "Expected 0 parser errors, got {}",
            p.errors.len()
        );
    }

    // ── I6.5a ProgressGuard regression tests ──────────────────────────
    // These tests verify that the parser terminates (does not infinite-loop)
    // on malformed input, regardless of error recovery quality.

    fn assert_parsing_terminates(input: &str) {
        let l = Lexer::new(input);
        let mut session = CompilerSession::default();
        let mut p = Parser::new(l, &mut session, FileId::new());
        let _program = p.parse_program();
        // The parser must finish in bounded time.
        // We don't check error count or statement count — only that it returned.
    }

    #[test]
    fn test_progress_guard_incomplete_function() {
        // Missing function name: `دالة` with no identifier after it
        assert_parsing_terminates("دالة");
        assert_parsing_terminates("دالة (): عدد { رجع 0 }");
        assert_parsing_terminates("دالة ()");
    }

    #[test]
    fn test_progress_guard_incomplete_impl() {
        // `تنفيذ` without struct name or body
        assert_parsing_terminates("تنفيذ");
        assert_parsing_terminates("تنفيذ نقطة {");
        assert_parsing_terminates("تنفيذ نقطة");
    }

    #[test]
    fn test_progress_guard_incomplete_impl_trait() {
        // `تطبيق` without trait name, struct name, or body
        assert_parsing_terminates("تطبيق");
        assert_parsing_terminates("تطبيق قابل_للطباعة لـ");
        assert_parsing_terminates("تطبيق قابل_للطباعة لـ نقطة {");
    }

    #[test]
    fn test_progress_guard_unclosed_block() {
        // `{` without matching `}`
        assert_parsing_terminates("دالة اختبار() {");
        assert_parsing_terminates("إذا (صحيح) {");
        assert_parsing_terminates("هيكل نقطة {");
    }

    #[test]
    fn test_progress_guard_unexpected_tokens_in_trait() {
        // Trait with garbage tokens inside body
        assert_parsing_terminates("صفة قابل_للطباعة { @@@@ !!!! }");
        assert_parsing_terminates("صفة قابل_للطباعة { 12345 }");
    }

    #[test]
    fn test_progress_guard_consecutive_errors_in_block() {
        // Multiple malformed statements in a row inside a block
        assert_parsing_terminates("{\n     دالة \n     @@@@ \n     تنفيذ \n }");
        assert_parsing_terminates("{\n     دالة \n     {\n     }");
    }

    #[test]
    fn test_progress_guard_nested_unclosed_blocks() {
        // Unclosed nested blocks
        assert_parsing_terminates("دالة اختبار() { إذا (صحيح) {");
        assert_parsing_terminates("هيكل نقطة { دالة () {");
    }
}
