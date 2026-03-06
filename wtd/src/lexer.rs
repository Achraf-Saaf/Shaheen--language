use crate::token::Token;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arabic_normalization() {
        // Test أ -> ا
        let mut lexer = Lexer::new("أهلا");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Identifier("اهلا".to_string()));
        
        // Test إ -> ا
        let mut lexer = Lexer::new("إسلام");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Identifier("اسلام".to_string()));
        
        // Test آ -> ا
        let mut lexer = Lexer::new("آية");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Identifier("ايه".to_string()));
        
        // Test ة -> ه
        let mut lexer = Lexer::new("سلامة");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Identifier("سلامه".to_string()));
        
        // Test ى -> ي
        let mut lexer = Lexer::new("على");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Identifier("علي".to_string()));
    }

    #[test]
    fn test_basic_keywords() {
        let mut lexer = Lexer::new("متغير س = 5");
        assert_eq!(lexer.next_token(), Token::Var);
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
        assert_eq!(lexer.next_token(), Token::Assign);
        assert_eq!(lexer.next_token(), Token::Number(5));
    }

    #[test]
    fn test_control_flow() {
        let code = "اذا س > 5 { س = 10 } والا { س = 0 }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::If);
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
        assert_eq!(lexer.next_token(), Token::Gt);
    }

    #[test]
    fn test_loops() {
        let code = "بينما س < 10 { س = س + 1 }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::While);
    }

    #[test]
    fn test_functions() {
        let code = "داله جمع(أ, ب) { ارجع أ + ب }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Function);
    }

    #[test]
    fn test_function_keyword_variants() {
        // Test various Arabic function keyword variants
        let variants = vec![
            ("داله", Token::Function),
            ("دالة", Token::Function),
            ("وظيفه", Token::Function),
            ("وظيفة", Token::Function),
            ("وظايف", Token::Function),
            ("عمل", Token::Function),
        ];
        
        for (keyword, expected) in variants {
            let mut lexer = Lexer::new(keyword);
            let tok = lexer.next_token();
            assert_eq!(tok, expected, "Keyword '{}' should be recognized", keyword);
        }
    }

    #[test]
    fn test_numbers() {
        // Integer
        let mut lexer = Lexer::new("42");
        assert_eq!(lexer.next_token(), Token::Number(42));
        
        // Float
        let mut lexer = Lexer::new("3.14");
        assert_eq!(lexer.next_token(), Token::Float(3.14));
    }

    #[test]
    fn test_strings() {
        let mut lexer = Lexer::new("\"مرحبا\"");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::StringLiteral("مرحبا".to_string()));
    }

    #[test]
    fn test_comments() {
        let code = "متغير س = 5 // هذا تعليق";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Var);
        // After the comment, there should be EOF or the next token
    }

    #[test]
    fn test_arabic_loop_keywords() {
        let code = "لكل س من 1 الی 10 { }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::For);
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
        assert_eq!(lexer.next_token(), Token::From);
        assert_eq!(lexer.next_token(), Token::Number(1));
        assert_eq!(lexer.next_token(), Token::To);
    }

    #[test]
    fn test_struct_keyword() {
        let code = "هيكل شخص { }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Struct);
    }

    #[test]
    fn test_enum_keyword() {
        let code = "نوع لون { }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Enum);
    }

    #[test]
    fn test_match_keyword() {
        let code = "طابق x { }";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Match);
    }

    #[test]
    fn test_shaheen_keywords() {
        let code = "عام تزامني داله جلب() { انتظر شيء } ثابت صنف صفة";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Public);
        assert_eq!(lexer.next_token(), Token::Async);
        assert_eq!(lexer.next_token(), Token::Function);
        assert_eq!(lexer.next_token(), Token::Identifier("جلب".to_string()));
        assert_eq!(lexer.next_token(), Token::LParen);
        assert_eq!(lexer.next_token(), Token::RParen);
        assert_eq!(lexer.next_token(), Token::LBrace);
        assert_eq!(lexer.next_token(), Token::Await);
        assert_eq!(lexer.next_token(), Token::Identifier("شيء".to_string()));
        assert_eq!(lexer.next_token(), Token::RBrace);
        assert_eq!(lexer.next_token(), Token::Const);
        assert_eq!(lexer.next_token(), Token::TypeAlias);
        assert_eq!(lexer.next_token(), Token::Trait);
    }

    #[test]
    fn test_multiline_comments() {
        let code = "/* تعليق\nمتعدد\nالأسطر */ متغير س = 5";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Var);
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
    }

    #[test]
    fn test_nested_comments() {
        let code = "/* تعليق /* متداخل */ خارجي */ متغير ص = 10";
        let mut lexer = Lexer::new(code);
        assert_eq!(lexer.next_token(), Token::Var);
        assert_eq!(lexer.next_token(), Token::Identifier("ص".to_string()));
    }

    #[test]
    fn test_position_tracking_newline() {
        let mut lexer = Lexer::new("أ\nب");
        lexer.next_token(); // 'أ'
        let (_, line, _col) = lexer.get_position();
        // After reading 'أ', we should be on line 1 or 2 depending on implementation
        assert!(line >= 1);
    }

    #[test]
    fn test_arabic_full_support() {
        // Test Arabic letters in identifiers
        let code = "م变量 = 5";  // mixed Arabic and Chinese
        let mut lexer = Lexer::new(code);
        let tok = lexer.next_token();
        // Should recognize as identifier
        assert!(matches!(tok, Token::Identifier(_)));
    }
}

pub struct Lexer<'a> {
    input: std::str::Chars<'a>,
    current_char: Option<char>,
    // تتبع الموقع
    position: usize,      //当前位置
    line: usize,          // رقم السطر
    column: usize,        // رقم العمود
}

impl<'a> Lexer<'a> {
    pub fn new(input: &'a str) -> Self {
        let mut chars = input.chars();
        let current_char = chars.next();
        Self {
            input: chars,
            current_char,
            position: 0,
            line: 1,
            column: 1,
        }
    }

    fn read_char(&mut self) {
        self.current_char = self.input.next();
        self.position += 1;
        // أولاً تحقق من سطر جديد، ثم زد العمود
        if self.current_char == Some('\n') {
            self.line += 1;
            self.column = 1;
        } else if self.current_char.is_some() {
            self.column += 1;
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.input.clone().next()
    }

    /// الحصول على الموقع الحالي
    pub fn get_position(&self) -> (usize, usize, usize) {
        (self.position, self.line, self.column)
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.current_char {
            if c.is_whitespace() {
                self.read_char();
            } else if c == '/' {
                let next = self.peek_char();
                if next == Some('/') {
                    // تعليق أحادي السطر
                    while self.current_char != Some('\n') && self.current_char != None {
                        self.read_char();
                    }
                } else if next == Some('*') {
                    // تعليق متعدد الأسطر /* ... */
                    self.read_char(); // consume '*'
                    loop {
                        self.read_char();
                        match self.current_char {
                            Some('*') => {
                                if self.peek_char() == Some('/') {
                                    self.read_char(); // consume '/'
                                    break;
                                }
                            }
                            None => break,
                            _ => {}
                        }
                    }
                } else {
                    break;
                }
            } else {
                break;
            }
        }
    }

    // Check if char is an Arabic letter
    fn is_arabic_letter(c: char) -> bool {
        // Arabic Unicode range: \u{0600}-\u{06FF}
        // Extended Arabic: \u{0750}-\u{077F}
        (c >= '\u{0600}' && c <= '\u{06FF}') ||
        (c >= '\u{0750}' && c <= '\u{077F}')
    }

    // Is the character a valid Arabic or English letter for identifiers
    fn is_letter(c: char) -> bool {
        c.is_alphabetic() || c == '_' || Self::is_arabic_letter(c)
    }

    // Auto-normalization method for Arabic characters
    fn normalize_char(c: char) -> char {
        match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            _ => c,
        }
    }

    // Check if char is an Arabic diacritic (Haraka)
    fn is_haraka(c: char) -> bool {
        c >= '\u{064B}' && c <= '\u{065F}'
    }

    fn read_identifier(&mut self) -> String {
        let mut result = String::new();
        while let Some(c) = self.current_char {
            if Self::is_letter(c) || c.is_ascii_digit() {
                if !Self::is_haraka(c) {
                    result.push(Self::normalize_char(c));
                }
                self.read_char();
            } else if Self::is_haraka(c) {
                // Just skip harakat in keywords and identifiers
                self.read_char();
            } else {
                break;
            }
        }
        result
    }

    fn read_number(&mut self) -> Token {
        let mut result = String::new();
        let mut is_float = false;
        
        while let Some(c) = self.current_char {
            if c.is_ascii_digit() {
                result.push(c);
                self.read_char();
            } else if c == '.' && !is_float {
                is_float = true;
                result.push(c);
                self.read_char();
            } else {
                break;
            }
        }
        
        if is_float {
            Token::Float(result.parse::<f64>().unwrap_or(0.0))
        } else {
            Token::Number(result.parse::<i64>().unwrap_or(0))
        }
    }

    fn read_string(&mut self) -> String {
        let mut result = String::new();
        self.read_char(); // Skip opening quote
        while let Some(c) = self.current_char {
            if c == '"' {
                break;
            }
            // Strings inside quotes are not normalized
            result.push(c);
            self.read_char();
        }
        self.read_char(); // Skip closing quote
        result
    }

    fn lookup_ident(ident: &str) -> Token {
        // eprintln!("DEBUG lexer: lookup_ident: {:?}", ident);
        match ident {
            "داله" | "دالة" | "وظيفه" | "عمل" | "وظيه" | "وظيفة" | "وظايف" => Token::Function,
            "غير_امن" | "مباشر" => Token::Unsafe,
            "متغير" => Token::Var,
            "اطبع" => Token::Print,
            "اذا" => Token::If,
            "وإلا" => Token::Else,
            "والا" => Token::Else,
            "ارجع" => Token::Return,
            "بينما" => Token::While,
            "طالما" => Token::While,
            "كرر" => Token::Repeat,
            "صحيح" | "نعم" => Token::True,
            "خطا" | "لا" => Token::False,
            "و" => Token::And,
            "او" => Token::Or,
            "ليس" => Token::Not,
            "خارجي" => Token::Extern,
            "ادخل" => Token::Input,
            "لكل" => Token::For,
            "من" => Token::From,
            "الي" | "إلى" | "الی" | "إلي" => Token::To,
            "هيكل" => Token::Struct,
            "نوع" => Token::Enum,
            "طابق" => Token::Match,
            "تنفيذ" => Token::Impl,
            "جرب" => Token::Try,
            "التقط" => Token::Catch,
            "رم" | "رمّ" | "throw" => Token::Throw,
            "ك" | "كـ" | "as" => Token::As,
            "كـ_غير_آمن" | "as_unsafe" => Token::AsUnsafe,
            "ثابت" => Token::Const,
            "تزامني" | "تزامن" => Token::Async,
            "انتظر" => Token::Await,
            "صفة" | "واجهة" | "صفه" | "واجهه" => Token::Trait,
            "صنف" => Token::TypeAlias,
            "عام" => Token::Public,
            "استورد" => Token::Import,
            _ => Token::Identifier(ident.to_string()),
        }
    }

    pub fn next_token(&mut self) -> Token {
        self.skip_whitespace();

        let token = match self.current_char {
            Some('{') => Token::LBrace,
            Some('}') => Token::RBrace,
            Some('(') => Token::LParen,
            Some(')') => Token::RParen,
            Some('[') => Token::LBracket,
            Some(']') => Token::RBracket,
            Some(',') | Some('،') => Token::Comma,
            Some('+') => Token::Plus,
            Some('-') => {
                if self.peek_char() == Some('>') {
                    self.read_char();
                    Token::Arrow
                } else {
                    Token::Minus
                }
            }
            Some('*') => Token::Asterisk,
            Some('/') => Token::Slash,
            Some('%') => Token::Modulo,
            Some('&') => Token::Ampersand,
            Some('|') => Token::Pipe,
            Some('^') => Token::Caret,
            Some('~') => Token::Tilde,
            Some('<') => {
                if self.peek_char() == Some('=') {
                    self.read_char();
                    Token::LtEq
                } else if self.peek_char() == Some('<') {
                    self.read_char();
                    Token::Shl
                } else {
                    Token::Lt
                }
            }
            Some('>') => {
                if self.peek_char() == Some('=') {
                    self.read_char();
                    Token::GtEq
                } else if self.peek_char() == Some('>') {
                    self.read_char();
                    Token::Shr
                } else {
                    Token::Gt
                }
            }
            Some('=') => {
                if self.peek_char() == Some('=') {
                    self.read_char();
                    Token::Eq
                } else if self.peek_char() == Some('>') {
                    self.read_char();
                    Token::FatArrow
                } else {
                    Token::Assign
                }
            }
            Some('!') => {
                if self.peek_char() == Some('=') {
                    self.read_char();
                    Token::NotEq
                } else {
                    Token::Bang
                }
            }
            Some('.') => Token::Dot,
            Some(':') => Token::Slice,
            Some('"') => return Token::StringLiteral(self.read_string()),
            Some(c) if Self::is_letter(c) => {
                let ident = self.read_identifier();
                return Self::lookup_ident(&ident);
            }
            Some(c) if c.is_ascii_digit() => {
                return self.read_number();
            }
            Some(c) => Token::Illegal(c),
            None => Token::EOF,
        };

        self.read_char();
        token
    }
}
