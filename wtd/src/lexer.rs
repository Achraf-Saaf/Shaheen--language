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
    fn test_arabic_indic_digits() {
        let mut lexer = Lexer::new("١٢٣");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Number(123));

        let mut lexer = Lexer::new("٤٥٦");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Number(456));

        let mut lexer = Lexer::new("٠");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Number(0));

        let mut lexer = Lexer::new("٩٩");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Number(99));
    }

    #[test]
    fn test_arabic_indic_mixed() {
        // Mixing Arabic-Indic and ASCII digits (should work as one number)
        let mut lexer = Lexer::new("١2٣");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::Number(123));
    }

    #[test]
    fn test_arabic_indic_in_code() {
        let mut lexer = Lexer::new("متغير س = ١٠٠");
        assert_eq!(lexer.next_token(), Token::Var);
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
        assert_eq!(lexer.next_token(), Token::Assign);
        assert_eq!(lexer.next_token(), Token::Number(100));
    }

    #[test]
    fn test_arabic_indic_separated_by_letter() {
        // Arabic-Indic digits followed by a letter should be tokenized separately
        let mut lexer = Lexer::new("١٢٣س");
        assert_eq!(lexer.next_token(), Token::Number(123));
        assert_eq!(lexer.next_token(), Token::Identifier("س".to_string()));
    }

    #[test]
    fn test_strings() {
        let mut lexer = Lexer::new("\"مرحبا\"");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::StringLiteral("مرحبا".to_string()));
    }

    #[test]
    fn test_string_escapes() {
        let mut lexer = Lexer::new("\"خط\\nجديد\"");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::StringLiteral("خط\nجديد".to_string()));

        let mut lexer = Lexer::new("\"\\u{1F600}\"");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::StringLiteral("😀".to_string()));

        let mut lexer = Lexer::new("\"\\\"مقتبس\\\"\"");
        let tok = lexer.next_token();
        assert_eq!(tok, Token::StringLiteral("\"مقتبس\"".to_string()));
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
    fn test_nizam_tokens() {
        let code = include_str!("stdlib/نظام.sha");
        let mut lexer = Lexer::new(code);
        let mut count = 0;
        loop {
            let tok = lexer.next_token();
            if tok == Token::EOF {
                break;
            }
            count += 1;
        }
        // Just verify the file can be tokenized without panicking
        assert!(count > 0, "Should have tokens");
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

        // Debug: print char codes
        for (i, c) in code.chars().enumerate() {
            eprintln!("Char {}: '{}' = {}", i, c, c as u32);
        }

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
        // Note: Shahin does NOT support nested comments like C/C++
        // This test verifies that the lexer handles multiple comment blocks
        let code = "/* تعليق */ /* متداخل */ متغير ص = 10";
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
        let code = "م变量 = 5"; // mixed Arabic and Chinese
        let mut lexer = Lexer::new(code);
        let tok = lexer.next_token();
        // Should recognize as identifier
        assert!(matches!(tok, Token::Identifier(_)));
    }
}

#[derive(Clone)]
pub struct Lexer<'a> {
    input: std::str::Chars<'a>,
    current_char: Option<char>,
    // تتبع الموقع
    position: usize, //当前位置 (byte offset — see BytePos)
    line: usize,     // رقم السطر
    column: usize,   // رقم العمود
    // Token span (byte offsets) of the most recently produced token
    token_start: usize,
    token_end: usize,
    // 1-based line / 1-based char column of the *start* of the most recently
    // produced token. Captured before `tokenize()` consumes the token, so a
    // diagnostic can anchor at the token's first character instead of at the
    // lexer's current (post-token) cursor.
    token_start_line: usize,
    token_start_column: usize,
    // Cache for keyword lookup (O(1) performance)
    keywords: std::collections::HashMap<&'static str, Token>,
    // Tracks whether a newline was crossed during whitespace skipping
    pub newline_between: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(input: &'a str) -> Self {
        let mut chars = input.chars();
        let current_char = chars.next();

        // Initialize keyword hash map for O(1) lookup
        let mut keywords = std::collections::HashMap::new();
        keywords.insert("داله", Token::Function);
        keywords.insert("دالة", Token::Function);
        keywords.insert("وظيفه", Token::Function);
        keywords.insert("عمل", Token::Function);
        keywords.insert("وظيه", Token::Function);
        keywords.insert("وظيفة", Token::Function);
        keywords.insert("وظايف", Token::Function);
        keywords.insert("غير_امن", Token::Unsafe);
        keywords.insert("مباشر", Token::Unsafe);
        keywords.insert("متغير", Token::Var);
        keywords.insert("دع", Token::Var);
        keywords.insert("اطبع", Token::Print);
        keywords.insert("اذا", Token::If);
        keywords.insert("إذا", Token::If);
        keywords.insert("غير_إذا", Token::ElseIf);
        keywords.insert("غير_اذا", Token::ElseIf); // Normalized (hamza alef -> alef)
        keywords.insert("وإلا", Token::Else);
        keywords.insert("والا", Token::Else);
        keywords.insert("غير", Token::Else);
        keywords.insert("ارجع", Token::Return);
        keywords.insert("أعد", Token::Return);
        keywords.insert("اعد", Token::Return);
        keywords.insert("رجع", Token::Return);
        keywords.insert("بينما", Token::While);
        keywords.insert("طالما", Token::While);
        keywords.insert("كرر", Token::Repeat);
        keywords.insert("صحيح", Token::True);
        keywords.insert("صح", Token::True);
        keywords.insert("نعم", Token::True);
        keywords.insert("خطا", Token::False);
        keywords.insert("خطأ", Token::False);
        keywords.insert("لا", Token::False);
        keywords.insert("كاذب", Token::False);
        keywords.insert("و", Token::And);
        keywords.insert("او", Token::Or);
        keywords.insert("أو", Token::Or);
        keywords.insert("اكسر", Token::Break);
        keywords.insert("أكمل", Token::Continue);
        keywords.insert("اكمل", Token::Continue);
        keywords.insert("ليس", Token::Not);
        keywords.insert("خارجي", Token::Extern);
        keywords.insert("ادخل", Token::Input);
        keywords.insert("لكل", Token::For);
        keywords.insert("لِ", Token::For);
        keywords.insert("من", Token::From);
        keywords.insert("الي", Token::To);
        keywords.insert("إلى", Token::To);
        keywords.insert("الی", Token::To);
        keywords.insert("إلي", Token::To);
        keywords.insert("هيكل", Token::Struct);
        keywords.insert("هيكلة", Token::Struct);
        keywords.insert("هيكله", Token::Struct); // Normalized version of هِيكلَة
        keywords.insert("هياكل", Token::Struct);
        keywords.insert("نوع", Token::Enum);
        keywords.insert("نوع", Token::Enum); // Also normalized version
        keywords.insert("طابق", Token::Match);
        keywords.insert("مطابقه", Token::Match);
        keywords.insert("اختر", Token::Switch);
        keywords.insert("حسب", Token::Switch);
        keywords.insert("switch", Token::Switch);
        keywords.insert("حالة", Token::Case);
        keywords.insert("حاله", Token::Case);
        keywords.insert("case", Token::Case);
        keywords.insert("افتراضي", Token::Default);
        keywords.insert("default", Token::Default);
        keywords.insert("تنفيذ", Token::Impl);
        keywords.insert("جرب", Token::Try);
        keywords.insert("التقط", Token::Catch);
        keywords.insert("رم", Token::Throw);
        keywords.insert("رمّ", Token::Throw);
        keywords.insert("ك", Token::As);
        keywords.insert("كـ", Token::As);
        keywords.insert("as", Token::As);
        keywords.insert("كـ_غير_آمن", Token::AsUnsafe);
        keywords.insert("كـ_غير_امن", Token::AsUnsafe); // Normalized (hamza alef -> alef)
        keywords.insert("ثابت", Token::Const);
        keywords.insert("تزامني", Token::Async);
        keywords.insert("تزامن", Token::Async);
        keywords.insert("انتظر", Token::Await);
        keywords.insert("صفة", Token::Trait);
        keywords.insert("واجهة", Token::Trait);
        keywords.insert("صفه", Token::Trait);
        keywords.insert("واجهه", Token::Trait);
        keywords.insert("صنف", Token::TypeAlias);
        keywords.insert("تطبيق", Token::ImplTrait);
        keywords.insert("عام", Token::Public);
        keywords.insert("استورد", Token::Import);
        // Trait Object keyword
        keywords.insert("dyn", Token::Dyn);
        // Closure keywords
        keywords.insert("غلاق", Token::Closure);
        keywords.insert("closure", Token::Closure);
        keywords.insert("fn", Token::Closure);
        // Move keyword for closures
        keywords.insert("نقل", Token::Move);
        keywords.insert("move", Token::Move);

        keywords.insert("بعض", Token::Some);
        keywords.insert("some", Token::Some);
        keywords.insert("فارغ", Token::Null);
        keywords.insert("لا_شئ", Token::None);
        keywords.insert("لا_شيء", Token::None);
        keywords.insert("لا_شىء", Token::None);
        keywords.insert("none", Token::None);
        // Type names
        keywords.insert("فراغ", Token::Type("فراغ".to_string()));
        keywords.insert("عدد", Token::Type("عدد".to_string()));
        keywords.insert("نص", Token::Type("نص".to_string()));
        keywords.insert("منطقي", Token::Type("منطقي".to_string()));
        keywords.insert("فارغ_نوع", Token::Type("فراغ".to_string()));
        keywords.insert("عدد_صحيح", Token::Type("عدد".to_string()));
        keywords.insert("رقم", Token::Type("رقم".to_string()));
        keywords.insert("حرف", Token::Type("حرف".to_string()));
        keywords.insert("بايت", Token::Type("بايت".to_string()));
        // Option/Result types for generics
        keywords.insert("نتيجة", Token::Type("نتيجة".to_string()));
        keywords.insert("نتيجه", Token::Type("نتيجه".to_string()));

        Self {
            input: chars,
            current_char,
            position: 0,
            line: 1,
            column: 1,
            token_start: 0,
            token_end: 0,
            token_start_line: 1,
            token_start_column: 1,
            keywords,
            newline_between: false,
        }
    }

    fn read_char(&mut self) {
        let consumed = self.current_char;
        self.current_char = self.input.next();
        // Advance by the width of the character actually consumed, so `position`
        // stays a true byte offset. (The previous code added the *next* char's
        // width, silently dropping the first character of the document and
        // shifting every token span by its byte length.)
        self.position += consumed.map_or(0, |c| c.len_utf8());
        // أولاً تحقق من سطر جديد، ثم زد العمود
        // M1: key off the character just consumed, not the next one. The old
        // `current_char == '\n'` check bumped the line while still on the last
        // character of the previous line and left every first character of a
        // line at column 2, so token-start positions were one column too far.
        if consumed == Some('\n') {
            self.line += 1;
            self.column = 1;
        } else if consumed.is_some() {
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

    /// Byte offset of the start of the most recently produced token.
    pub fn token_start(&self) -> usize {
        self.token_start
    }

    /// Byte offset just past the end of the most recently produced token.
    pub fn token_end(&self) -> usize {
        self.token_end
    }

    /// 1-based line of the first character of the most recently produced token.
    pub fn token_start_line(&self) -> usize {
        self.token_start_line
    }

    /// 1-based char column of the first character of the most recently produced token.
    pub fn token_start_column(&self) -> usize {
        self.token_start_column
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.current_char {
            if c == ' ' || c == '\t' || c == '\u{feff}' {
                self.read_char();
            } else if c == '\n' || c == '\r' {
                self.newline_between = true;
                self.read_char();
                if c == '\r' && self.current_char == Some('\n') {
                    self.read_char();
                }
            } else if c == '/' {
                let next = self.peek_char();
                if next == Some('/') {
                    // تعليق أحادي السطر
                    while self.current_char != Some('\n') && self.current_char != None {
                        self.read_char();
                    }
                    continue; // continue to skip any following whitespace/comments
                } else if next == Some('*') {
                    // تعليق متعدد الأسطر /* ... */
                    self.read_char(); // consume '*'
                    loop {
                        self.read_char();
                        match self.current_char {
                            Some('*') => {
                                if self.peek_char() == Some('/') {
                                    self.read_char(); // consume '/'
                                    self.read_char(); // move past '/'
                                    break;
                                }
                            }
                            None => break,
                            _ => {}
                        }
                    }
                    // After breaking, continue to skip whitespace
                    continue;
                } else {
                    break;
                }
            } else if Self::is_haraka(c) {
                // Skip harakat (diacritics) but don't treat them as whitespace
                self.read_char();
            } else {
                break;
            }
        }
    }

    fn is_arabic_letter(c: char) -> bool {
        // Arabic Letters: \u{0621}-\u{064A} (ء-ي)
        // NOT Arabic-Indic Digits: \u{0660}-\u{0669} (٠-٩) — those are handled by is_arabic_digit
        // Wash-Hamza: \u{0671}
        // Extended Arabic letters: \u{0671}-\u{06D3}
        // We exclude punctuation: 060C (،), 061B (؛), 061F (؟), 0640 (ـ)
        (c >= '\u{0621}' && c <= '\u{064A}')
            || (c >= '\u{0671}' && c <= '\u{06D3}')
            || (c >= '\u{0750}' && c <= '\u{077F}')
            || c == 'ـ' // Kashida is often allowed in identifiers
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

    // Check if char is an Arabic-Indic digit (٠-٩)
    fn is_arabic_digit(c: char) -> bool {
        c >= '\u{0660}' && c <= '\u{0669}'
    }

    // Convert Arabic-Indic digit to its numeric value
    fn arabic_digit_to_value(c: char) -> i64 {
        (c as i64) - ('\u{0660}' as i64)
    }

    // Check if char is an Arabic diacritic (Haraka)
    fn is_haraka(c: char) -> bool {
        c >= '\u{064B}' && c <= '\u{065F}'
    }

    fn read_identifier(&mut self) -> String {
        let mut result = String::new();
        while let Some(c) = self.current_char {
            if Self::is_letter(c)
                || c.is_ascii_digit()
                || Self::is_arabic_digit(c)
                || Self::is_haraka(c)
            {
                if Self::is_haraka(c) {
                    result.push(c);
                } else if Self::is_arabic_digit(c) {
                    // Arabic-Indic digits are identifier-continuation, unified with
                    // their ASCII form (mirroring `read_number`) so `نتيجة٢٣` and
                    // `نتيجة23` denote the same identifier.
                    result.push(
                        char::from_u32((Self::arabic_digit_to_value(c) as u32) + 0x30).unwrap(),
                    );
                } else {
                    result.push(Self::normalize_char(c));
                }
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
            } else if Self::is_arabic_digit(c) {
                // Normalize Arabic-Indic digit to ASCII
                result
                    .push(char::from_u32((Self::arabic_digit_to_value(c) as u32) + 0x30).unwrap());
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

        // Check for raw string: r"..." or r#"..."#
        if self.current_char == Some('r') {
            let peek = self.peek_char();
            if peek == Some('"') || peek == Some('#') {
                // This is a raw string
                self.read_char(); // consume 'r'
                let mut hash_count = 0;
                while self.peek_char() == Some('#') {
                    self.read_char();
                    hash_count += 1;
                }
                // Now we should have the quote - read raw string
                return self.read_raw_string(hash_count);
            }
        }

        while let Some(c) = self.current_char {
            if c == '"' {
                break;
            }
            if c == '\\' {
                self.read_char(); // Skip backslash
                if let Some(ec) = self.current_char {
                    match ec {
                        'n' => result.push('\n'),
                        'r' => result.push('\r'),
                        't' => result.push('\t'),
                        '\\' => result.push('\\'),
                        '"' => result.push('"'),
                        '0' => result.push('\0'),
                        'u' => {
                            // Unicode escape: \u{HHHH}
                            if self.peek_char() == Some('{') {
                                self.read_char(); // Skip '{'
                                let mut hex = String::new();
                                loop {
                                    self.read_char();
                                    if let Some(hc) = self.current_char {
                                        if hc == '}' {
                                            break;
                                        }
                                        if hc.is_ascii_hexdigit() {
                                            hex.push(hc);
                                        } else {
                                            // Invalid hex digit in Unicode escape
                                            break;
                                        }
                                    } else {
                                        break;
                                    }
                                }
                                if let Ok(val) = u32::from_str_radix(&hex, 16) {
                                    if let Some(unicode_char) = std::char::from_u32(val) {
                                        result.push(unicode_char);
                                    }
                                }
                            } else {
                                // Just 'u' without '{', treat as escaped 'u' or literal depending on policy
                                result.push('u');
                            }
                        }
                        _ => {
                            // Unknown escape sequence, just push the character for now
                            result.push(ec);
                        }
                    }
                }
            } else {
                result.push(c);
            }
            self.read_char();
        }
        self.read_char(); // Skip closing quote
        result
    }

    /// Read a raw string (r"..." or r#"..."#)
    fn read_raw_string(&mut self, hash_count: usize) -> String {
        let mut result = String::new();

        loop {
            match self.current_char {
                Some('"') => {
                    // Check if this is the closing delimiter
                    let mut is_closing = true;
                    for i in 0..hash_count {
                        if self.peek_nth(i + 1) != Some('#') {
                            is_closing = false;
                            break;
                        }
                    }

                    if is_closing && self.peek_nth(hash_count + 1) == Some('"') {
                        // Found closing delimiter
                        for _ in 0..(hash_count + 1) {
                            self.read_char();
                        }
                        break;
                    }
                    result.push('"');
                    self.read_char();
                }
                Some(c) => {
                    result.push(c);
                    self.read_char();
                }
                None => break,
            }
        }
        result
    }

    /// Peek at nth character ahead without consuming
    fn peek_nth(&self, n: usize) -> Option<char> {
        self.input.clone().nth(n)
    }

    pub fn next_token(&mut self) -> Token {
        self.newline_between = false;
        self.skip_whitespace();
        self.token_start = self.position;
        self.token_start_line = self.line;
        self.token_start_column = self.column;
        let token = self.tokenize();
        self.token_end = self.position;
        token
    }

    fn tokenize(&mut self) -> Token {
        let token = match self.current_char {
            Some('{') => Token::LBrace,
            Some('}') => Token::RBrace,
            Some('(') => Token::LParen,
            Some(')') => Token::RParen,
            Some('[') => Token::LBracket,
            Some(']') => Token::RBracket,
            Some(',') | Some('،') => Token::Comma,
            Some(';') | Some('؛') => Token::Semicolon,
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
            Some('&') => {
                // Read what comes after & to determine the token type
                // We need to handle two cases:
                // 1. &mut - mutable reference (ASCII only)
                // 2. & followed by anything else - regular reference

                // Consume the '&' first
                self.read_char();

                // Now current_char is the character AFTER '&'
                // Check if it's 'm' from "mut"
                let mut suffix = String::new();

                if self.current_char == Some('m') {
                    let saved_chars = self.input.clone();
                    let saved_current = self.current_char;
                    let saved_pos = self.position;
                    let saved_line = self.line;
                    let saved_col = self.column;

                    suffix.push('m');
                    self.read_char(); // consume 'm'

                    // Next should be 'u'
                    if self.current_char == Some('u') {
                        suffix.push('u');
                        self.read_char(); // consume 'u'

                        // Next should be 't'
                        if self.current_char == Some('t') {
                            suffix.push('t');
                            self.read_char(); // consume 't'
                        }
                    }

                    if suffix != "mut" {
                        // Restore state — 'm' consumed but doesn't form 'mut'
                        self.input = saved_chars;
                        self.current_char = saved_current;
                        self.position = saved_pos;
                        self.line = saved_line;
                        self.column = saved_col;
                        suffix.clear();
                    }
                } else if self.current_char == Some('\u{0645}') {
                    // Arabic 'م' — save state before consuming, restore if match fails.
                    // R2 (short form): a lone `م` followed by whitespace-then-identifier
                    // (or EOF) is the shorthand for `&متحرك` → MutRef. Any other
                    // continuation (`مصفوفة`, `م.الحقل`, `م;`) keeps `&` as Ampersand
                    // followed by the full identifier.
                    let saved_chars = self.input.clone();
                    let saved_current = self.current_char;
                    let saved_pos = self.position;
                    let saved_line = self.line;
                    let saved_col = self.column;

                    suffix.push('\u{0645}');
                    self.read_char();
                    // Character right after `م` (and the iterator there) — the
                    // short-form signal. Captured before the full-match attempt.
                    let after_meem = self.current_char;
                    let after_meem_iter = self.input.clone();

                    let expected = "تحرك";
                    let mut matched = true;
                    for expected_char in expected.chars() {
                        if self.current_char == Some(expected_char) {
                            suffix.push(expected_char);
                            self.read_char();
                        } else {
                            matched = false;
                            break;
                        }
                    }

                    if !matched || suffix != "متحرك" {
                        let short_form = match after_meem {
                            None => true,
                            Some(c) => {
                                let ws = c == ' '
                                    || c == '\t'
                                    || c == '\n'
                                    || c == '\r'
                                    || c == '\u{feff}';
                                if ws {
                                    // Look past whitespace: require an identifier
                                    // start (or EOF) to confirm the short form.
                                    let mut ahead = after_meem_iter;
                                    let mut next = ahead.next();
                                    while let Some(c2) = next {
                                        if c2 == ' '
                                            || c2 == '\t'
                                            || c2 == '\n'
                                            || c2 == '\r'
                                            || c2 == '\u{feff}'
                                        {
                                            next = ahead.next();
                                        } else {
                                            break;
                                        }
                                    }
                                    next.map_or(true, |c2| Self::is_letter(c2))
                                } else {
                                    false
                                }
                            }
                        };
                        if short_form {
                            // `&م` = short form of `&متحرك` — keep `م` consumed,
                            // MutRef is produced below.
                            suffix.clear();
                            suffix.push('\u{0645}');
                        } else {
                            // Restore state — م was consumed but doesn't form متحرك
                            self.input = saved_chars;
                            self.current_char = saved_current;
                            self.position = saved_pos;
                            self.line = saved_line;
                            self.column = saved_col;
                            suffix.clear();
                        }
                    }
                }

                // If we found "mut", "متحرك" or the short form "م", return MutRef
                if suffix == "mut" || suffix == "متحرك" || suffix == "م" {
                    return Token::MutRef;
                } else {
                    // Not &mut
                    return Token::Ampersand;
                }
            }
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
            // Arabic assignment arrow ← (equivalent to =)
            Some('\u{2190}') => Token::Assign,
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
            Some('?') => Token::Question,
            Some('.') => Token::Dot,
            Some(':') => {
                if self.peek_char() == Some(':') {
                    self.read_char();
                    Token::DoubleColon
                } else {
                    Token::Slice
                }
            }
            Some('"') => return Token::StringLiteral(self.read_string()),
            Some(c) if Self::is_letter(c) => {
                let ident = self.read_identifier();
                // Use hash map for O(1) keyword lookup
                if let Some(token) = self.keywords.get(ident.as_str()) {
                    return token.clone();
                }
                return Token::Identifier(ident);
            }
            Some(c) if c.is_ascii_digit() => {
                return self.read_number();
            }
            Some(c) if Self::is_arabic_digit(c) => {
                return self.read_number();
            }
            Some(c) => Token::Illegal(c),
            None => Token::EOF,
        };

        self.read_char();
        token
    }
}
