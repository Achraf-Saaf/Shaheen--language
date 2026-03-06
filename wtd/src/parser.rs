use crate::ast::{Identifier, Program, Statement, VarStatement, Expression, IntegerLiteral, FloatLiteral, StringLiteral, BooleanLiteral, ArrayLiteral, IndexExpression, SliceExpression, ForStatement, PrintStatement, InputStatement, FunctionStatement, FunctionParameter, PrefixExpression, InfixExpression, ExpressionStatement, BlockStatement, IfExpression, FunctionLiteral, CallExpression, ReturnStatement, UnsafeBlockStatement, WhileExpression, RepeatExpression, ExternStatement, StructStatement, StructField, StructLiteral, StructFieldValue, FieldAccess, EnumStatement, EnumVariant, MatchExpression, MatchArm, ImplStatement, MethodCall, TryCatchExpression, ThrowExpression, TypeAliasStatement, TraitStatement, TraitMethod, AwaitExpression, BlockExpression, ImportStatement, CastExpression};
use crate::lexer::Lexer;
use crate::token::Token;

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
    in_condition: bool,
}

impl<'a> Parser<'a> {
    pub fn new(mut l: Lexer<'a>) -> Self {
        let cur_token = l.next_token();
        let peek_token = l.next_token();
        
        Self {
            l,
            cur_token,
            peek_token,
            errors: Vec::new(),
            in_condition: false,
        }
    }

    pub fn errors(&self) -> &Vec<String> {
        &self.errors
    }

    /// الحصول على الموقع الحالي للم lexer
    pub fn get_position(&self) -> (usize, usize, usize) {
        self.l.get_position()
    }

    /// إنشاء معرف (أبسط شكل)
    fn identifier(&self, value: String) -> Identifier {
        Identifier {
            token: Token::Identifier(value.clone()),
            value,
        }
    }

    // ==================== Error Recovery ====================
    
    /// Tokens that can start a new statement - recovery points
    #[allow(dead_code)]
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
        self.peek_token = self.l.next_token();
    }

    pub fn parse_program(&mut self) -> Program {
        let mut program = Program {
            statements: Vec::new(),
        };

        let mut iterations = 0;
        const MAX_ITERATIONS: usize = 10000;

        while self.cur_token != Token::EOF {
            iterations += 1;
            if iterations > MAX_ITERATIONS {
                eprintln!("_parser error: maximum iterations reached in parse_program");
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

        program
    }

    fn parse_statement(&mut self) -> Option<Box<dyn Statement>> {
        match self.cur_token {
            Token::Var => self.parse_var_statement(),
            Token::Return => self.parse_return_statement(),
            Token::Unsafe => self.parse_unsafe_block_statement(),
            Token::Print => self.parse_print_statement(),
            Token::Input => self.parse_input_statement(),
            Token::Function => {
                self.parse_function_statement(false, false)
            }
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
                        self.errors.push(format!("غير متوقع بعد 'عام تزامني': {:?}", self.peek_token));
                        None
                    }
                } else if self.peek_token_is(Token::Trait) {
                    self.next_token();
                    self.parse_trait_statement(true)
                } else if self.peek_token_is(Token::TypeAlias) {
                    self.next_token();
                    self.parse_type_alias_statement(true)
                } else {
                    self.errors.push(format!("غير متوقع بعد 'عام': {:?}", self.peek_token));
                    None
                }
            }
            Token::Async => {
                if self.peek_token_is(Token::Function) {
                    self.next_token();
                    self.parse_function_statement(false, true)
                } else {
                    self.errors.push(format!("غير متوقع بعد 'تزامني': {:?}", self.peek_token));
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
            Token::Throw => self.parse_throw_statement(),
            Token::Import => self.parse_import_statement(),
            _ => {
                self.parse_expression_statement()
            }
        }
    }

    fn parse_throw_statement(&mut self) -> Option<Box<dyn Statement>> {
        // Parse the throw expression
        let throw_expr = self.parse_throw_expression()?;
        
        Some(Box::new(ExpressionStatement {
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
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::StringLiteral(val) => val.clone(),
                _ => String::from(""),
            },
        };

        Some(Box::new(ImportStatement {
            token,
            path,
        }))
    }

    fn parse_expression_statement(&mut self) -> Option<Box<dyn Statement>> {
        let expr = self.parse_expression(Precedence::Lowest);
        
        if expr.is_none() {
            // Expression parsing failed - skip this token to avoid infinite loop
            self.next_token();
            return None;
        }
        
        // Don't advance here - the caller will handle it
        
        let stmt = ExpressionStatement {
            token: self.cur_token.clone(),
            expression: expr,
        };

        Some(Box::new(stmt))
    }

    fn parse_var_statement(&mut self) -> Option<Box<dyn Statement>> {
        let var_token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        let mut var_type = None;
        if self.peek_token_is(Token::Slice) { // ':'
            self.next_token();
            if self.expect_peek_identifier() {
                var_type = Some(Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                });
            }
        }

        if !self.expect_peek(Token::Assign) {
            return None;
        }
        
        self.next_token(); // تجاوز الـ Assign

        let value = self.parse_expression(Precedence::Lowest);

        // Don't advance here - the caller will handle it

        Some(Box::new(VarStatement {
            token: var_token,
            name,
            var_type,
            value,
        }))
    }

    fn parse_return_statement(&mut self) -> Option<Box<dyn Statement>> {
        let stmt_token = self.cur_token.clone();
        
        self.next_token();
        
        let return_value = self.parse_expression(Precedence::Lowest);
        
        // Don't advance here - the caller will handle it
        
        Some(Box::new(ReturnStatement {
            token: stmt_token,
            return_value,
        }))
    }

    fn parse_unsafe_block_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(UnsafeBlockStatement {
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
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::RParen) {
            return None;
        }

        Some(Box::new(InputStatement {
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
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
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
                    token: Token::Identifier("عدد".to_string()),
                    value: "عدد".to_string(),
                });
            }
        }

        let mut return_type = None;
        if self.peek_token_is(Token::Arrow) || self.peek_token_is(Token::As) {
            self.next_token();
            if self.expect_peek_identifier() {
                return_type = Some(Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::new(),
                    }
                });
            }
        }

        Some(Box::new(ExternStatement {
            token,
            name,
            parameters,
            parameter_types,
            return_type,
            is_inline: false,
        }))
    }

    fn parse_function_statement(&mut self, is_public: bool, is_async: bool) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone();

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::LParen) {
            return None;
        }

        let parameters = self.parse_function_parameters();

        let mut return_type = None;
        if self.peek_token_is(Token::As) { // 'كـ'
            self.next_token();
            if self.expect_peek_identifier() {
                return_type = Some(Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                });
            }
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(FunctionStatement {
            token,
            name,
            parameters,
            return_type,
            body,
            is_inline: false,
            is_public,
            is_async,
        }))
    }

    fn parse_print_statement(&mut self) -> Option<Box<dyn Statement>> {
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
            token,
            expression,
        }))
    }

    fn parse_expression(&mut self, precedence: Precedence) -> Option<Box<dyn Expression>> {
        // Prefix parsers
        let mut left_exp = match &self.cur_token {
            Token::Identifier(val) => Some(Box::new(Identifier {
                token: self.cur_token.clone(),
                value: val.clone(),
            }) as Box<dyn Expression>),
            Token::Number(val) => Some(Box::new(IntegerLiteral {
                token: self.cur_token.clone(),
                value: *val,
            }) as Box<dyn Expression>),
            Token::Float(val) => Some(Box::new(FloatLiteral {
                token: self.cur_token.clone(),
                value: *val,
            }) as Box<dyn Expression>),
            Token::StringLiteral(val) => Some(Box::new(StringLiteral {
                token: self.cur_token.clone(),
                value: val.clone(),
            }) as Box<dyn Expression>),
            Token::True | Token::False => self.parse_boolean(),
            Token::Bang | Token::Minus | Token::Not | Token::Tilde => self.parse_prefix_expression(),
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
            Token::LBrace => {
                // LBrace at expression level is NOT a valid prefix.
                // Blocks are handled at the statement level, not here.
                // If we get here, something is wrong - return None
                self.errors.push(format!("Unexpected LBrace at expression level at {:?}", self.cur_token));
                None
            }
            _ => {
                self.errors.push(format!("لا يوجد معرب بادئ للرمز {:?} في السطر", self.cur_token));
                None
            }
        };

        // Infix parsers - also include cast operators (As, AsUnsafe)
        let has_infix_or_call = matches!(
            self.peek_token,
            Token::Plus | Token::Minus | Token::Slash | Token::Asterisk | Token::Modulo | Token::Ampersand | Token::Pipe | Token::Caret | Token::Shl | Token::Shr | Token::Eq | Token::NotEq | Token::Lt | Token::Gt | Token::LtEq | Token::GtEq | Token::Assign | Token::And | Token::Or | Token::LBracket | Token::Dot | Token::As | Token::AsUnsafe
        ) || self.peek_token_is(Token::LParen);

        // Struct literals follow an identifier with {
        // But NOT if we are parsing a condition (where { starts the block)
        let can_be_struct_literal = !self.in_condition && self.peek_token_is(Token::LBrace);
        
        while self.peek_token != Token::EOF && (precedence < self.peek_precedence() || has_infix_or_call || can_be_struct_literal) {
            let next_is_infix = matches!(
                self.peek_token,
                Token::Plus | Token::Minus | Token::Slash | Token::Asterisk | Token::Modulo | Token::Ampersand | Token::Pipe | Token::Caret | Token::Shl | Token::Shr | Token::Eq | Token::NotEq | Token::Lt | Token::Gt | Token::LtEq | Token::GtEq | Token::Assign | Token::And | Token::Or | Token::LBracket | Token::Dot | Token::As | Token::AsUnsafe
            );
            
            let next_is_call = self.peek_token_is(Token::LParen);

            // Check for struct literal: identifier followed by { 
            // Only when it's a valid type name (not a keyword/statement)
            let is_struct_literal: bool = if can_be_struct_literal {
                if let Some(ref left) = left_exp {
                    if let Some(id) = left.as_any().downcast_ref::<Identifier>() {
                        !self.is_keyword(&id.value)
                    } else { false }
                } else { false }
            } else { false };

            if is_struct_literal {
                // This is a struct literal like "Type { ... }"
                
                // Extract the type name
                let struct_type = left_exp.as_ref().unwrap().as_any().downcast_ref::<Identifier>().unwrap().clone();
                
                // Advance past the identifier and the {
                self.next_token(); // now at {
                self.next_token(); // now at first field or }
                
                // Parse struct fields
                let mut fields = Vec::new();
                while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
                    if let Token::Identifier(field_name_str) = &self.cur_token {
                        let field_name = Identifier {
                            token: self.cur_token.clone(),
                            value: field_name_str.clone(),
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
                    self.errors.push(format!("خطأ: نتوقع '}}' لإغلاق الهيكل، لكن وجدنا: {:?}", self.cur_token));
                }

                left_exp = Some(Box::new(StructLiteral {
                    token: Token::Struct,
                    struct_type: struct_type,
                    fields,
                }));
                continue;
            }
            if !next_is_infix && !next_is_call {
                return left_exp;
            }

            self.next_token();

            if let Some(left) = left_exp {
                if self.current_token_is(Token::LParen) {
                    left_exp = self.parse_call_expression(left);
                } else if self.current_token_is(Token::LBracket) {
                    left_exp = self.parse_index_expression(left);
                } else if self.current_token_is(Token::Dot) {
                    left_exp = self.parse_field_access(left);
                } else {
                    left_exp = self.parse_infix_expression(left);
                }
            } else {
                return None;
            }
        }

        left_exp
    }

    fn parse_prefix_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let operator = match &token {
            Token::Bang | Token::Not => String::from("!"),
            Token::Minus => String::from("-"),
            Token::Tilde => String::from("~"),
            _ => String::from(""),
        };

        self.next_token();

        Some(Box::new(PrefixExpression {
            token,
            operator,
            right: self.parse_expression(Precedence::Prefix).unwrap_or(Box::new(IntegerLiteral{token: Token::Number(0), value: 0})),
        }))
    }

    fn parse_infix_expression(&mut self, left: Box<dyn Expression>) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        
        // Handle cast expressions specially
        if self.current_token_is(Token::As) || self.current_token_is(Token::AsUnsafe) {
            let is_unsafe = self.current_token_is(Token::AsUnsafe);
            
            // Advance past the As/AsUnsafe token
            self.next_token();
            
            // Parse the target type (should be an identifier)
            let target_type = match &self.cur_token {
                Token::Identifier(type_name) => Identifier {
                    token: self.cur_token.clone(),
                    value: type_name.clone(),
                },
                _ => {
                    self.errors.push(format!("خطأ: نتوقع اسم النوع بعد 'كـ'، ولكن وجدنا: {:?}", self.cur_token));
                    return None;
                }
            };
            
            return Some(Box::new(CastExpression {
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
            token,
            left,
            operator,
            right: self.parse_expression(precedence).unwrap_or(Box::new(IntegerLiteral{token: Token::Number(0), value: 0})),
        }))
    }

    fn parse_boolean(&mut self) -> Option<Box<dyn Expression>> {
        let val = self.cur_token == Token::True;
        Some(Box::new(BooleanLiteral {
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

    fn parse_if_expression(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();

        self.next_token();
        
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
        if self.peek_token_is(Token::Else) {
            self.next_token(); // consume RBrace, move to Else
            self.next_token(); // consume Else, move to If or LBrace

            if self.current_token_is(Token::If) {
                if let Some(else_if) = self.parse_if_expression() {
                    alternative = Some(Box::new(ExpressionStatement {
                        token: Token::If,
                        expression: Some(else_if),
                    }) as Box<dyn Statement>);
                }
            } else if self.current_token_is(Token::LBrace) {
                alternative = Some(Box::new(self.parse_block_statement()) as Box<dyn Statement>);
            } else {
                self.errors.push(format!(
                    "خطأ: بعد 'والا' نتوقع '{{' أو 'اذا' ولكن وجدنا: {:?}", 
                    self.cur_token
                ));
            }
        }

        Some(Box::new(IfExpression {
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
            token,
            count,
            body,
        }))
    }

    fn parse_block_statement(&mut self) -> BlockStatement {
        let mut block = BlockStatement {
            token: self.cur_token.clone(),
            statements: Vec::new(),
        };

        self.next_token();

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            if let Some(stmt) = self.parse_statement() {
                block.statements.push(stmt);
            }
            
            // Advance past the statement. 
            // If the statement was a block-based one (If, For, While), its parse method
            // left cur_token at the closing RBrace. We need to move past it.
            // If it was a simple statement (Var, Expression), we also move past its last token.
            self.next_token();
        }

        // Consuming the closing brace is now handled by the caller/loop
        if !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
             // We stopped early due to some error, but we should be at RBrace
        }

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
        if self.peek_token_is(Token::As) {
            self.next_token();
            if self.expect_peek_identifier() {
                return_type = Some(Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                });
            }
        }

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let body = self.parse_block_statement();

        Some(Box::new(FunctionLiteral {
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
        let name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        let mut param_type = None;
        if self.peek_token_is(Token::Slice) { // ':'
            self.next_token();
            if self.expect_peek_identifier() {
                param_type = Some(Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                });
            }
        }

        FunctionParameter { name, param_type }
    }

    fn parse_call_expression(&mut self, function: Box<dyn Expression>) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let arguments = self.parse_call_arguments();

        Some(Box::new(CallExpression {
            token,
            function,
            arguments,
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
        if let Token::Identifier(_) = self.peek_token {
            self.next_token();
            true
        } else {
            self.errors.push(format!("الرمز المتوقع هو (اسم متغير)، لكن وجدنا: {:?}", self.peek_token));
            false
        }
    }

    fn expect_peek_string_literal(&mut self) -> bool {
        if let Token::StringLiteral(_) = self.peek_token {
            self.next_token();
            true
        } else {
            self.errors.push(format!("الرمز المتوقع هو (نص)، لكن وجدنا: {:?}", self.peek_token));
            false
        }
    }

    fn peek_error(&mut self, t: Token) {
        let msg = format!(
            "خطأ: كنا نتوقع الرمز {:?} لكننا وجدنا {:?}",
            t, self.peek_token
        );
        self.errors.push(msg);
    }

    fn parse_array_literal(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        let elements = self.parse_expression_list(Token::RBracket);
        Some(Box::new(ArrayLiteral { token, elements }))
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

    fn parse_index_expression(&mut self, left: Box<dyn Expression>) -> Option<Box<dyn Expression>> {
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
                    token,
                    left,
                    index: start_index,
                }))
            }
        }
    }

    fn parse_field_access(&mut self, left: Box<dyn Expression>) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        
        self.next_token();
        
        if let Token::Identifier(field_name) = &self.cur_token {
            let field = Identifier {
                token: self.cur_token.clone(),
                value: field_name.clone(),
            };
            
            // Check if it's a method call: obj.method(args)
            if self.peek_token_is(Token::LParen) {
                self.next_token();
                let arguments = self.parse_call_arguments();
                return Some(Box::new(MethodCall {
                    token,
                    object: left,
                    method: field,
                    arguments,
                }));
            }
            // Always return FieldAccess for obj.field / Type.Variant
            // Disambiguation happens in the semantic analyzer
            Some(Box::new(FieldAccess {
                token,
                object: left,
                field,
            }))
        } else {
            self.errors.push(format!("كنا نتوقع اسم الحقل، لكن وجدنا: {:?}", self.cur_token));
            None
        }
    }

    fn parse_for_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'لكل'

        if !self.expect_peek_identifier() {
            return None;
        }

        let variable = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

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
            token,
            variable,
            start,
            end,
            body,
        }))
    }

    // ==================== Struct Parsing ====================
    
    fn parse_struct_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'هيكل'

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let fields = self.parse_struct_fields();

        // We've already advanced past the RBrace in parse_struct_fields
        // Just verify we're not at EOF
        if self.current_token_is(Token::EOF) {
            return None;
        }

        Some(Box::new(StructStatement {
            token,
            name,
            fields,
        }))
    }

    fn parse_struct_fields(&mut self) -> Vec<StructField> {
        let mut fields = Vec::new();

        // Skip the opening brace
        self.next_token();

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Parse field name - cur_token should be the field name
            if let Token::Identifier(field_name_str) = &self.cur_token {
                // We have a field name, read it
                let field_name = Identifier {
                    token: self.cur_token.clone(),
                    value: field_name_str.clone(),
                };

                // Advance to and check for colon
                self.next_token();
                if !self.current_token_is(Token::Slice) {
                    break;
                }

                // Advance to field type
                self.next_token();
                let field_type = Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                };

                fields.push(StructField {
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
            self.errors.push(format!("كنا نتوقع اسم الهيكل، لكن وجدنا: {:?}", self.cur_token));
            return None;
        }

        let struct_name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        // Expect opening brace
        if !self.expect_peek(Token::LBrace) {
            self.errors.push(format!("كنا نتوقع '{{' بعد اسم الهيكل، لكن وجدنا: {:?}", self.cur_token));
            return None;
        }

        // Parse methods
        let mut methods = Vec::new();
        self.next_token(); // Move past the brace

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
                }
            } else {
                // Skip unknown tokens
                self.next_token();
            }
        }

        if !self.expect_peek(Token::RBrace) {
            self.errors.push(format!("كنا نتوقع '}}' بعد_methods، لكن وجدنا: {:?}", self.cur_token));
            return None;
        }

        Some(Box::new(ImplStatement {
            token,
            struct_name,
            methods,
        }))
    }

    // ==================== Enum Parsing ====================
    
    fn parse_enum_statement(&mut self) -> Option<Box<dyn Statement>> {
        let token = self.cur_token.clone(); // 'نوع'

        if !self.expect_peek_identifier() {
            return None;
        }

        let name = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let variants = self.parse_enum_variants();

        if !self.expect_peek(Token::RBrace) {
            return None;
        }

        Some(Box::new(EnumStatement {
            token,
            name,
            variants,
        }))
    }

    fn parse_enum_variants(&mut self) -> Vec<EnumVariant> {
        let mut variants = Vec::new();

        // Skip the opening brace
        self.next_token();

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            // Parse variant name
            if !self.expect_peek_identifier() {
                break;
            }

            let variant_name = Identifier {
                token: self.cur_token.clone(),
                value: match &self.cur_token {
                    Token::Identifier(val) => val.clone(),
                    _ => String::from(""),
                },
            };

            // Check for associated type (optional)
            let associated_type = if self.peek_token_is(Token::LParen) {
                self.next_token(); // skip (
                self.next_token(); // move to type
                
                let t = Identifier {
                    token: self.cur_token.clone(),
                    value: match &self.cur_token {
                        Token::Identifier(val) => val.clone(),
                        _ => String::from(""),
                    },
                };
                
                if !self.expect_peek(Token::RParen) {
                    None
                } else {
                    Some(t)
                }
            } else {
                None
            };

            variants.push(EnumVariant {
                name: variant_name,
                associated_type,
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
            // Pattern - we don't advance BEFORE calling parse_match_pattern
            let pattern = self.parse_match_pattern();
            if pattern.is_none() {
                self.next_token();
                continue;
            }
            let pattern = pattern.unwrap();

            // After parse_match_pattern, cur_token is the pattern itself.
            // peek_token should be =>
            if !self.expect_peek(Token::FatArrow) {
                break;
            }
            self.next_token(); // Now at consequence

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
                    let arg = self.parse_expression(Precedence::Lowest).unwrap_or(Box::new(IntegerLiteral { token: print_token.clone(), value: 0 }));
                    if self.peek_token_is(Token::RParen) {
                        self.next_token(); // Move to )
                    }
                    Box::new(CallExpression {
                        token: print_token.clone(),
                        function: Box::new(Identifier {
                            token: print_token,
                            value: "اطبع".to_string(),
                        }),
                        arguments: vec![arg],
                    })
                } else {
                    Box::new(Identifier { token: print_token, value: "اطبع".to_string() })
                }
            } else {
                self.parse_expression(Precedence::Lowest).unwrap_or(Box::new(IntegerLiteral { token: self.cur_token.clone(), value: 0 }))
            };

            arms.push(MatchArm {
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
            token,
            expression,
            arms,
        }))
    }


    
    // Parse a simple match pattern: integer, identifier, or underscore (as identifier)
    fn parse_match_pattern(&mut self) -> Option<Box<dyn Expression>> {
        let token = self.cur_token.clone();
        match &token {
            Token::Number(n) => {
                Some(Box::new(IntegerLiteral { token: token.clone(), value: *n }))
            }
            Token::Identifier(s) => {
                Some(Box::new(Identifier { token: token.clone(), value: s.clone() }))
            }
            Token::True => {
                Some(Box::new(BooleanLiteral { token: token.clone(), value: true }))
            }
            Token::False => {
                Some(Box::new(BooleanLiteral { token: token.clone(), value: false }))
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
            self.errors.push(format!("Expected Catch but found {:?}", self.cur_token));
            return None;
        }
        
        // Move past Catch to get to LParen
        self.next_token();
        
        // Parse catch variable in parentheses: التقط(خطأ)
        if !self.current_token_is(Token::LParen) {
            self.errors.push(format!("Expected LParen but found {:?}", self.cur_token));
            return None;
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let catch_var = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from("خطأ"),
            },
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
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::Assign) {
            return None;
        }

        if !self.expect_peek_identifier() {
            return None;
        }

        let underlying_type = Identifier {
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        Some(Box::new(TypeAliasStatement {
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
            token: self.cur_token.clone(),
            value: match &self.cur_token {
                Token::Identifier(val) => val.clone(),
                _ => String::from(""),
            },
        };

        if !self.expect_peek(Token::LBrace) {
            return None;
        }

        let mut methods = Vec::new();
        self.next_token(); // Move past '{'

        while !self.current_token_is(Token::RBrace) && !self.current_token_is(Token::EOF) {
            let mut is_async = false;
            
            if self.current_token_is(Token::Async) {
                is_async = true;
                self.next_token();
            }

            if !self.current_token_is(Token::Function) {
                self.errors.push(format!("كنا نتوقع دالة في الصفة، لكن وجدنا: {:?}", self.cur_token));
                break;
            }

            if !self.expect_peek_identifier() {
                break;
            }

            let method_name = Identifier {
                token: self.cur_token.clone(),
                value: match &self.cur_token {
                    Token::Identifier(val) => val.clone(),
                    _ => String::from(""),
                },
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
                        token: self.cur_token.clone(),
                        value: match &self.cur_token {
                            Token::Identifier(val) => val.clone(),
                            _ => String::from(""),
                        },
                    });
                }
            }

            methods.push(TraitMethod {
                name: method_name,
                parameters,
                return_type,
                is_async,
            });

            // If a body is provided, it's an error in a trait definition for now,
            // or we could skip it. Let's just expect it ends here, maybe skip a semicolon if they exist.
            // Move to the next method declaration
            self.next_token();
        }

        if !self.current_token_is(Token::RBrace) {
            self.errors.push(format!("كنا نتوقع '}}' لإنهاء الصفة، لكن وجدنا: {:?}", self.cur_token));
            return None;
        }

        Some(Box::new(TraitStatement {
            token,
            name,
            methods,
            is_public,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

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
        let mut p = Parser::new(l);
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_public_type_alias_statement() {
        let input = "عام صنف مجسم = كائن";
        let l = Lexer::new(input);
        let mut p = Parser::new(l);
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
        let mut p = Parser::new(l);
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
        let mut p = Parser::new(l);
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_import_statement() {
        let input = "استورد \"المكتبه\"";
        let l = Lexer::new(input);
        let mut p = Parser::new(l);
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_async_function() {
        let input = "تزامني دالة جلب_بيانات() { }";
        let l = Lexer::new(input);
        let mut p = Parser::new(l);
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn test_await_expression() {
        let input = "انتظر جلب_بيانات()";
        let l = Lexer::new(input);
        let mut p = Parser::new(l);
        let program = p.parse_program();
        check_parser_errors(&p);
        assert_eq!(program.statements.len(), 1);
    }
}
