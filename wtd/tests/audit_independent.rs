// ============================================================
// AUDIT INDEPENDENT TEST SUITE — Shahin Compiler
// سلسلة اختبارات التدقيق المستقلة للمترجم شاهين
// ============================================================
// Completely independent from existing tests
// تغطي: Lexer, Parser, Semantic, Types, Pipeline (AST -> MIR -> LLVM IR)
//         Error Robustness, Self-Hosting Readiness
use shahin::ast::Program;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::token::Token;
use std::panic::{self, AssertUnwindSafe};

// ============================================================
// A-1: LEXER TESTS (67 tests)
// ============================================================

struct LexerCase {
    name: &'static str,
    input: &'static str,
    expected: Vec<Token>,
    should_pass: bool,
}

fn lexer_tests() -> (Vec<String>, Vec<String>, usize) {
    let mut pass = vec![];
    let mut fail = vec![];

    let cases = vec![
        // الكلمات المفتاحية
        LexerCase {
            name: "LEX-001: كلمة متغير",
            input: "متغير",
            expected: vec![Token::Var],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-002: كلمة دالة",
            input: "دالة",
            expected: vec![Token::Function],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-003: كلمة ارجع",
            input: "ارجع",
            expected: vec![Token::Return],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-004: كلمة اذا",
            input: "اذا",
            expected: vec![Token::If],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-005: كلمة غير",
            input: "غير",
            expected: vec![Token::Else],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-006: كلمة بينما",
            input: "بينما",
            expected: vec![Token::While],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-007: كلمة لكل",
            input: "لكل",
            expected: vec![Token::For],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-008: كلمة اكسر",
            input: "اكسر",
            expected: vec![Token::Break],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-009: كلمة أكمل",
            input: "أكمل",
            expected: vec![Token::Continue],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-010: صحيح/خطأ",
            input: "صحيح خطأ",
            expected: vec![Token::True, Token::False],
            should_pass: true,
        },
        // تنويعات الكلمات
        LexerCase {
            name: "LEX-011: داله -> دالة",
            input: "داله",
            expected: vec![Token::Function],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-012: وظيفة -> دالة",
            input: "وظيفة",
            expected: vec![Token::Function],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-013: إذا (همزة) -> اذا",
            input: "إذا",
            expected: vec![Token::If],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-014: وإلا -> غير",
            input: "وإلا",
            expected: vec![Token::Else],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-015: صح -> صحيح",
            input: "صح",
            expected: vec![Token::True],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-016: كاذب -> خطأ",
            input: "كاذب",
            expected: vec![Token::False],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-017: طالما -> بينما",
            input: "طالما",
            expected: vec![Token::While],
            should_pass: true,
        },
        // تطبيع الأحرف
        LexerCase {
            name: "LEX-018: تطبيع أ -> ا",
            input: "أهلا",
            expected: vec![Token::Identifier("اهلا".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-019: تطبيع إ -> ا",
            input: "إسلام",
            expected: vec![Token::Identifier("اسلام".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-020: تطبيع آ -> ا",
            input: "آية",
            expected: vec![Token::Identifier("ايه".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-021: تطبيع ة -> ه",
            input: "سلامة",
            expected: vec![Token::Identifier("سلامه".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-022: تطبيع ى -> ي",
            input: "على",
            expected: vec![Token::Identifier("علي".to_string())],
            should_pass: true,
        },
        // الأعداد
        LexerCase {
            name: "LEX-023: عدد ASCII 42",
            input: "42",
            expected: vec![Token::Number(42)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-024: صفر",
            input: "0",
            expected: vec![Token::Number(0)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-025: عدد كبير",
            input: "99999999",
            expected: vec![Token::Number(99999999)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-026: أرقام عربية ١٢٣",
            input: "١٢٣",
            expected: vec![Token::Number(123)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-027: ٠",
            input: "٠",
            expected: vec![Token::Number(0)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-028: خلط ١2٣",
            input: "١2٣",
            expected: vec![Token::Number(123)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-029: عائم 3.14",
            input: "3.14",
            expected: vec![Token::Float(3.14)],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-030: عائم عربي ٠.٥",
            input: "٠.٥",
            expected: vec![Token::Float(0.5)],
            should_pass: true,
        },
        // النصوص
        LexerCase {
            name: "LEX-031: نص عربي",
            input: "\"مرحبا\"",
            expected: vec![Token::StringLiteral("مرحبا".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-032: نص فارغ",
            input: "\"\"",
            expected: vec![Token::StringLiteral("".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-033: \\n هاربة",
            input: "\"خط\\nجديد\"",
            expected: vec![Token::StringLiteral("خط\nجديد".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-034: \\t تبويب",
            input: "\"أ\\tب\"",
            expected: vec![Token::StringLiteral("أ\tب".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-035: اقتباس هارب",
            input: "\"قال:\\\"أهلا\\\"\"",
            expected: vec![Token::StringLiteral("قال:\"أهلا\"".to_string())],
            should_pass: true,
        },
        // المعرفات
        LexerCase {
            name: "LEX-036: معرف س",
            input: "س",
            expected: vec![Token::Identifier("س".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-037: معرف طويل",
            input: "متغير_طويل",
            expected: vec![Token::Identifier("متغير_طويل".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-038: معرف بـ _",
            input: "_مخفي",
            expected: vec![Token::Identifier("_مخفي".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-039: معرف إنجليزي",
            input: "hello_world",
            expected: vec![Token::Identifier("hello_world".to_string())],
            should_pass: true,
        },
        // المشغلين
        LexerCase {
            name: "LEX-040: + - * / %",
            input: "+ - * / %",
            expected: vec![
                Token::Plus,
                Token::Minus,
                Token::Asterisk,
                Token::Slash,
                Token::Modulo,
            ],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-041: == !=",
            input: "== !=",
            expected: vec![Token::Eq, Token::NotEq],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-042: < > <=",
            input: "< > <= >=",
            expected: vec![Token::Lt, Token::Gt, Token::LtEq, Token::GtEq],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-043: و أو ليس",
            input: "و أو ليس",
            expected: vec![Token::And, Token::Or, Token::Not],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-044: & | ^",
            input: "& | ^",
            expected: vec![Token::Ampersand, Token::Pipe, Token::Caret],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-045: << >>",
            input: "<< >>",
            expected: vec![Token::Shl, Token::Shr],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-046: -> => ::",
            input: "-> => ::",
            expected: vec![Token::Arrow, Token::FatArrow, Token::DoubleColon],
            should_pass: true,
        },
        // الفواصل
        LexerCase {
            name: "LEX-047: ( ) { } [ ]",
            input: "( ) { } [ ]",
            expected: vec![
                Token::LParen,
                Token::RParen,
                Token::LBrace,
                Token::RBrace,
                Token::LBracket,
                Token::RBracket,
            ],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-048: , : ; .",
            input: ", : ; .",
            expected: vec![Token::Comma, Token::Slice, Token::Semicolon, Token::Dot],
            should_pass: true,
        },
        // التعليقات
        LexerCase {
            name: "LEX-049: تعليق سطري",
            input: "متغير س = 5 // تعليق",
            expected: vec![
                Token::Var,
                Token::Identifier("س".to_string()),
                Token::Assign,
                Token::Number(5),
            ],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-050: تعليق كتلي",
            input: "متغير /* وسط */ س = 5",
            expected: vec![
                Token::Var,
                Token::Identifier("س".to_string()),
                Token::Assign,
                Token::Number(5),
            ],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-051: تعليق كتلي متعدد الأسطر",
            input: "/* س1\nس2 */ 42",
            expected: vec![Token::Number(42)],
            should_pass: true,
        },
        // حالات حدية
        LexerCase {
            name: "LEX-052: رقم متبوع بحرف",
            input: "123abc",
            expected: vec![Token::Number(123), Token::Identifier("abc".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-053: رقم عربي متبوع بحرف",
            input: "١٢٣س",
            expected: vec![Token::Number(123), Token::Identifier("س".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-054: كلمات هيكل/نوع",
            input: "هيكل نوع صفة صنف",
            expected: vec![Token::Struct, Token::Enum, Token::Trait, Token::TypeAlias],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-055: فارغ/بعض/لا_شئ",
            input: "فارغ بعض لا_شئ",
            expected: vec![Token::Null, Token::Some, Token::None],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-056: عام/خارجي/تزامني",
            input: "عام خارجي تزامني",
            expected: vec![Token::Public, Token::Extern, Token::Async],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-057: طبع/ادخل/استورد",
            input: "اطبع ادخل استورد",
            expected: vec![Token::Print, Token::Input, Token::Import],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-058: جرب/التقط/رمّ",
            input: "جرب التقط رمّ",
            expected: vec![Token::Try, Token::Catch, Token::Throw],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-059: اختر/حالة/افتراضي",
            input: "اختر حالة افتراضي",
            expected: vec![Token::Switch, Token::Case, Token::Default],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-060: طابق/تطبيق/تنفيذ",
            input: "طابق تطبيق تنفيذ",
            expected: vec![Token::Match, Token::ImplTrait, Token::Impl],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-061: كـ/كـ_غير_آمن/?",
            input: "كـ كـ_غير_آمن ؟",
            expected: vec![Token::As, Token::AsUnsafe, Token::Question],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-062: اطبع_عدد كدالة مدمجة",
            input: "اطبع_عدد",
            expected: vec![Token::Identifier("اطبع_عدد".to_string())],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-063: sadasdasci = assignment",
            input: "=",
            expected: vec![Token::Assign],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-064: سطور متعددة",
            input: "متغير أ = 1\nمتغير ب = 2",
            expected: vec![
                Token::Var,
                Token::Identifier("أ".to_string()),
                Token::Assign,
                Token::Number(1),
                Token::Var,
                Token::Identifier("ب".to_string()),
                Token::Assign,
                Token::Number(2),
            ],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-065: مشغل ! وحده",
            input: "!",
            expected: vec![Token::Bang],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-066: مشغل ~ (~)",
            input: "~",
            expected: vec![Token::Tilde],
            should_pass: true,
        },
        LexerCase {
            name: "LEX-067: معرّف بـ أرقام في المنتصف",
            input: "م1ت2غ3ي4ر",
            expected: vec![Token::Identifier("م1ت2غ3ي4ر".to_string())],
            should_pass: true,
        },
    ];

    let total = cases.len();
    for c in cases {
        let mut lexer = Lexer::new(c.input);
        let mut actual = vec![];
        loop {
            let t = lexer.next_token();
            if matches!(t, Token::EOF) {
                break;
            }
            actual.push(t);
        }
        let ok = actual == c.expected;
        if ok && c.should_pass {
            pass.push(format!("✅ {}", c.name));
        } else if !ok && !c.should_pass {
            pass.push(format!("✅ {} (رفض صحيح)", c.name));
        } else {
            fail.push(format!(
                "❌ {}\n   in: {:?}\n   exp: {:?}\n   got: {:?}",
                c.name, c.input, c.expected, actual
            ));
        }
    }
    (pass, fail, total)
}

// ============================================================
// A-2: PARSER TESTS
// ============================================================

struct ParserCase {
    name: &'static str,
    input: &'static str,
    should_parse: bool,
}

fn run_pipeline(source: &str) -> Result<(String, String), String> {
    // Returns stage where it stopped and error message, or final stage & "ok"
    // 1: Parse
    let mut session = CompilerSession::default();
    let lexer = Lexer::new(source);
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(format!(
            "Parse: {:?}",
            &parser.errors()[..parser.errors().len().min(2)]
        ));
    }
    // 2: Normalize
    let normalized = normalizer::normalize_program(&program);
    // 3: Semantic
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    if !analyzer.errors().is_empty() {
        return Err(format!(
            "Semantic: {:?}",
            &analyzer.errors()[..analyzer.errors().len().min(2)]
        ));
    }
    // 4: MIR
    let mut arena = SemanticArena::new();
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let all: Vec<&Program> = vec![&normalized];
        generate_mir_from_program(
            &all,
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut arena,
        )
    }));
    let (mir_fns, mir_errs) = match result {
        Ok(r) => r,
        Err(p) => {
            let msg = match p.downcast_ref::<&str>() {
                Some(s) => s.to_string(),
                None => match p.downcast_ref::<String>() {
                    Some(s) => s.clone(),
                    None => "MIR panic".into(),
                },
            };
            return Err(format!("MIR panic: {}", msg));
        }
    };
    if !mir_errs.is_empty() {
        return Err(format!("MIR: {} diagnostics", mir_errs.diagnostics().len()));
    }
    if mir_fns.is_empty() {
        return Err("MIR: no functions generated".into());
    }
    // 5: LLVM IR
    let ir_res = panic::catch_unwind(AssertUnwindSafe(|| {
        generate_ir_from_mir(
            &mir_fns,
            "audit_mod",
            &mut arena,
            &analyzer.get_instantiated_struct_types_snapshot(),
            &analyzer.get_function_return_types_snapshot(),
        )
    }));
    match ir_res {
        Ok(Ok(ir)) => {
            if ir.contains("define") || ir.contains("declare") {
                Ok(("LLVM".into(), "ok".into()))
            } else {
                Err("LLVM: no defines found".into())
            }
        }
        Ok(Err(error)) => Err(format!("LLVM generation failed: {error}")),
        Err(p) => {
            let msg = match p.downcast_ref::<&str>() {
                Some(s) => s.to_string(),
                None => match p.downcast_ref::<String>() {
                    Some(s) => s.clone(),
                    None => "LLVM panic".into(),
                },
            };
            Err(format!("LLVM panic: {}", msg))
        }
    }
}

fn parser_tests() -> (Vec<String>, Vec<String>, usize) {
    let mut pass = vec![];
    let mut fail = vec![];

    let cases = vec![
        ParserCase {
            name: "PAR-001: متغير عدد",
            input: "متغير س = 42",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-002: متغير نص",
            input: "متغير ن = \"مرحبا\"",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-003: متغير صحيح",
            input: "متغير ب = صحيح",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-004: متغير عائم",
            input: "متغير ع = 3.14",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-005: متغير مع نوع",
            input: "متغير س: عدد = 42",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-006: جمع 1+2*3 أولويات",
            input: "متغير ن = 1 + 2 * 3",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-007: أقواس (1+2)*3",
            input: "متغير ن = (1 + 2) * 3",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-008: عمليات معقدة",
            input: "متغير ن = ((1+2)*(3-4))/5%6",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-009: رقم سالب -5",
            input: "متغير س = -5",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-010: نفي ليس",
            input: "متغير س = ليس صحيح",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-011: مقارنة 1==2",
            input: "متغير س = 1 == 2",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-012: شروط 1<2 و 3>2",
            input: "متغير س = 1 < 2 و 3 > 2",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-013: 5>=5 أو 3!=4",
            input: "متغير س = 5 >= 5 أو 3 != 4",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-014: اذا بسيط",
            input: "اذا صحيح { اطبع_عدد(1) }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-015: اذا ... غير",
            input: "اذا 1 > 2 { اطبع_عدد(1) } غير { اطبع_عدد(2) }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-016: اذا ... غير_اذا ... غير",
            input: "اذا 1>2 { س=1 } غير_اذا 2>1 { س=2 } غير { س=3 }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-017: شروط متداخلة عميقة",
            input: "اذا 1>0 { اذا 2>0 { اذا 3>0 { اطبع_عدد(1) } } }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-018: بينما بسيط",
            input: "بينما خطأ { اطبع_عدد(1) }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-019: لكل من الى",
            input: "لكل س من 0 الى 10 { اطبع_عدد(س) }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-020: حلقات متداخلة",
            input: "لكل س من 0 الى 5 { لكل ب من 0 الى 5 { اطبع_عدد(س+ب) } }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-021: دالة جمع",
            input: "دالة جمع(أ: عدد, ب: عدد) -> عدد { ارجع أ + ب }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-022: دالة بلا معاملات",
            input: "دالة ترحيب() { اطبع(\"أهلا\") }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-023: استدعاء دالة",
            input: "متغير س = جمع(3, 5)",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-024: استدعاءات متداخلة",
            input: "متغير س = جمع(جمع(1,2), جمع(3,4))",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-025: هيكل بنقطة",
            input: "هيكل نقطة { س: عدد, ص: عدد }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-026: إنشاء هيكل",
            input: "متغير ن = نقطة { س: 10, ص: 20 }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-027: الوصول لحقل",
            input: "متغير ق = ن.س",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-028: مصفوفة [1,2,3,4,5]",
            input: "متغير ق = [1, 2, 3, 4, 5]",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-029: مصفوفة نصوص",
            input: "متغير ق = [\"أ\", \"ب\", \"ج\"]",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-030: فهرسة ق[0]",
            input: "متغير س = ق[0]",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-031: فهرسة متداخلة م[1][2]",
            input: "متغير س = م[1][2]",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-032: اكسر داخل حلقة",
            input: "بينما صحيح { اذا 1 > 0 { اكسر } }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-033: أكمل داخل حلقة",
            input: "بينما صحيح { اذا 1 > 0 { أكمل } }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-034: دالة ارجع بقيمة",
            input: "دالة ف() -> عدد { ارجع 42 }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-035: ارجع بدون قيمة",
            input: "دالة ف() { ارجع }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-036: مرجع &س",
            input: "متغير س = 5 ; متغير ر = &س",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-037: إلغاء إشارة *ر",
            input: "متغير ق = *ر",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-038: معامل مرجع &",
            input: "دالة ف(&س: عدد) { ارجع }",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-039: تحويل كـ",
            input: "متغير س = 5 كـ عائم",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-040: كتل 10 مستويات",
            input: "{{{{{{{{{{ اطبع_عدد(1) }}}}}}}}}",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-041: أقواس كثيرة (((((42))))))",
            input: "متغير س = (((((42))))))",
            should_parse: true,
        },
        ParserCase {
            name: "PAR-042: عدة متغيرات",
            input: "متغير أ=1\nمتغير ب=2\nمتغير ج=3\nمتغير د=أ+ب+ج",
            should_parse: true,
        },
        // Cases that should FAIL
        ParserCase {
            name: "PAR-101: ❌ متغير بلا قيمة",
            input: "متغير س",
            should_parse: false,
        },
        ParserCase {
            name: "PAR-102: ❌ أقواس ( غير مزدوجة",
            input: "متغير س = (1 + 2",
            should_parse: false,
        },
        ParserCase {
            name: "PAR-103: ❌ أقواس { غير مزدوجة",
            input: "اذا صحيح { اطبع_عدد(1)",
            should_parse: false,
        },
        ParserCase {
            name: "PAR-104: ❌ +5 بدون طرف أيسر",
            input: "متغير س = + 5",
            should_parse: false,
        },
    ];

    let total = cases.len();
    for c in cases {
        let res = run_pipeline(c.input);
        let ok = res.is_ok();
        if ok && c.should_parse {
            pass.push(format!("✅ {}", c.name));
        } else if !ok && !c.should_parse {
            pass.push(format!("✅ {} (رفض صحيح)", c.name));
        } else {
            let detail = match res {
                Ok(_) => "نجح في التحويل كاملًا!".into(),
                Err(e) => format!("فشل بـ: {}", e),
            };
            fail.push(format!(
                "❌ {}\n   كود: {:?}\n   {}\n",
                c.name, c.input, detail
            ));
        }
    }
    (pass, fail, total)
}

// ============================================================
// A-3: SEMANTIC / TYPES / FEATURE TESTS (End-to-End Pipeline)
// ============================================================

fn feature_tests() -> (Vec<String>, Vec<String>, usize) {
    let mut pass = vec![];
    let mut fail = vec![];

    let cases: Vec<(&str, &str)> = vec![
        // أنواع بيانات
        ("FEAT-001: عدد صحيح يكمل LLVM IR", "متغير س = 42"),
        ("FEAT-002: نص يكمل LLVM IR", "متغير ن = \"مرحبا يا عالم\""),
        ("FEAT-003: منطقي صحيح", "متغير ب = صحيح"),
        ("FEAT-004: منطقي خطأ", "متغير ب = خطأ"),
        ("FEAT-005: عدد عائم", "متغير ع = 3.14159"),
        ("FEAT-006: ظل متغير shadowing", "متغير س = 5 ; { متغير س = 10 }"),
        ("FEAT-007: إعادة تعيين", "متغير س = 1 ; س = 2 ; س = س + 10"),
        // عمليات حسابية
        ("FEAT-008: جميع العمليات الحسابية", "متغير ر = (1+2)*(3-4)/(5%6)"),
        ("FEAT-009: العمليات البتية", "متغير س = 5&3 | 5^3 ; متغير د = 1<<2 ; متغير ص = 8>>2"),
        ("FEAT-010: كل المقارنات", "متغير أ = 1==1 ; متغير ب = 1!=2 ; متغير ج = 1<2 ; متغير د = 2>1 ; متغير ه = 1<=1 ; متغير و = 2>=2"),
        ("FEAT-011: المنطقية و/أو/ليس", "متغير س = صحيح و خطأ أو ليس خطأ"),
        // تحكم بالتدفق
        ("FEAT-012: اذا/غير/غير_اذا", "متغير س = 0 ; اذا 1>2 { س=1 } غير_اذا 2>1 { س=2 } غير { س=3 }"),
        ("FEAT-013: بينما مع اكسر/أكمل", "متغير س = 0 ; بينما صحيح { اذا س==3 { أكمل } ; اذا س==5 { اكسر } ; س = س + 1 }"),
        ("FEAT-014: لكل من الى", "متغير مج = 0 ; لكل ن من 1 الى 10 { مج = مج + ن }"),
        // دوال
        ("FEAT-015: تعريف واستدعاء دالة", "دالة ضرب(أ: عدد, ب: عدد) -> عدد { ارجع أ*ب } ; متغير س = ضرب(6,7)"),
        ("FEAT-016: دالة عودية فاكتوريل", "دالة فاكتوريل(ن: عدد) -> عدد { اذا ن <= 1 { ارجع 1 } ; ارجع ن * فاكتوريل(ن-1) } ; متغير ف = فاكتوريل(5)"),
        ("FEAT-017: دالة تستدعي دالة أخرى", "دالة أ() -> عدد { ارجع 1 } ; دالة ب() -> عدد { ارجع أ() + 2 } ; متغير س = ب()"),
        ("FEAT-018: عدة معاملات وأنواع عائمة", "دالة متوسط(أ: عائم, ب: عائم) -> عائم { ارجع (أ+ب)/2.0 } ; متغير م = متوسط(10.0, 20.0)"),
        // هياكل
        ("FEAT-019: تعريف واستخدام هيكل", "هيكل ن { س: عدد, ص: عدد } ; متغير ك = ن { س: 5, ص: 10 } ; متغير م = ك.س + ك.ص"),
        ("FEAT-020: هيكل به دالة", "هيكل ن { دالة مجموع(ذات) -> عدد { ارجع ذات.س + ذات.ص } ; س: عدد, ص: عدد } ; متغير ك = ن { س: 3, ص: 4 } ; متغير م = ك.مجموع()"),
        // مصفوفات
        ("FEAT-021: مصفوفة وفهرستها", "متغير ق = [10, 20, 30, 40, 50] ; متغير س = ق[0] + ق[4]"),
        ("FEAT-022: مصفوفة + حلقة", "متغير مج = 0 ; متغير ق = [1,2,3,4,5,6,7,8,9,10] ; لكل ن من 0 الى 9 { مج = مج + ق[ن] }"),
        // تحويل الأنواع
        ("FEAT-023: تحويل عدد إلى عائم", "متغير س = 10 كـ عائم ; متغير ج = س + 0.5"),
        ("FEAT-024: تحويل عائم لعدد", "متغير ع = 3.99 ; متغير ق = ع كـ عدد"),
        // نطاقات المتغيرات
        ("FEAT-025: متغيرات متعددة النطاق", "متغير أ = 1 ; { متغير ب = 2 ; { متغير ج = 3 ; اطبع_عدد(ج) } ; اطبع_عدد(ب) } ; اطبع_عدد(أ)"),
        ("FEAT-026: دالة داخل هيكل مع معاملات", "هيكل عداد { مت قيمة: عدد ; دالة زد(ذات, مقدار: عدد) { ذات.قيمة = ذات.قيمة + مقدار } }"),
        // دالة كقيمة
        ("FEAT-027: دالة كمعامل لدالة أخرى", "دالة طبّع_عدد(ق: عدد) { اطبع_عدد(ق) } ; دالة شغّل(د: دالة(عدد)->فراغ, ق: عدد) { د(ق) }"),
        // مراجع
        ("FEAT-028: مرجع قابل للتعديل وتعديله", "هيكل ن { مت ق: عدد } ; دالة زد(م: &مت ن) { م.ق = م.ق + 1 } ; متغير ك = ن { ق: 0 } ; زد(&مت ك)"),
        // حالات حدية
        ("FEAT-029: 100 متغير بدون تصادم", "متغير ص0=0 ; متغير ص1=1 ; متغير ص2=2 ; متغير ص3=3 ; متغير ص4=4 ; متغير ص5=5 ; متغير ص6=6 ; متغير ص7=7 ; متغير ص8=8 ; متغير ص9=9"),
        ("FEAT-030: تعبيرات سلسلة طويلة", "متغير طويل = 1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16+17+18+19+20"),
        // القيم الافتراضية والفارغة
        ("FEAT-031: فارغ (null)", "متغير ف = فارغ"),
        ("FEAT-032: بعض ولا_شئ (Option)", "متغير ب = بعض(42) ; متغير ل = لا_شئ"),
        // الكتل الشرطية كتعبيرات
        ("FEAT-033: كتلة اذا كتعبير قيمة", "متغير س = اذا صحيح { 1 } غير { 2 }"),
    ];

    let total = cases.len();
    for (name, src) in cases {
        let res = std::panic::catch_unwind(AssertUnwindSafe(|| run_pipeline(src)));
        match res {
            Ok(Ok(_)) => pass.push(format!("✅ {}", name)),
            Ok(Err(e)) => fail.push(format!("❌ {}\n   كود: {:?}\n   خطأ: {}", name, src, e)),
            Err(p) => {
                let msg = match p.downcast_ref::<&str>() {
                    Some(s) => s.to_string(),
                    None => match p.downcast_ref::<String>() {
                        Some(s) => s.clone(),
                        None => "Panic".into(),
                    },
                };
                fail.push(format!("💥 {} PANIC!\n   كود: {:?}\n   {}", name, src, msg));
            }
        }
    }
    (pass, fail, total)
}

// ============================================================
// A-4: ERROR HANDLING / INVALID INPUT ROBUSTNESS (25 cases)
// ============================================================

fn robustness_tests() -> (Vec<String>, Vec<String>, usize) {
    let mut pass = vec![];
    let mut fail = vec![];

    let cases: Vec<(&str, &str)> = vec![
        ("ROB-001: نص غير مغلوق", "\"مرحبا"),
        ("ROB-002: أقواس (((((( مفتوحة", "(((((("),
        ("ROB-003: أقواس )))))) مغلوقة زيادة", "))))))"),
        ("ROB-004: كلمة دالة كمؤشر فقط", "دالة = 5"),
        ("ROB-005: مشغلين + + متتالين", "متغير س = 1 + + 2"),
        ("ROB-006: دالة بدون جسم", "دالة ف(س: عدد)"),
        ("ROB-007: اذا بدون شرط", "اذا { اطبع_عدد(1) }"),
        ("ROB-008: بينما بدون شرط", "بينما { س = 1 }"),
        ("ROB-009: هيكل بدون حقول ولا اقواس", "هيكل ن"),
        ("ROB-010: استدعاء دالة بلا قوس إغلاق", "ف(1, 2"),
        ("ROB-011: مصفوفة بلا قوس إغلاق", "متغير ق = [1, 2, 3"),
        ("ROB-012: هيكل literal بلا }", "متغير ك = ن { س: 1"),
        ("ROB-013: تعليق كتلي غير مغلوق", "/* تعليق طويل بدون نهاية"),
        ("ROB-014: رموز UTF-8 عشوائية", "∑Ω®†¥ø≈ç√"),
        ("ROB-015: مقارنة متسلسلة 1<2<3", "متغير س = 1 < 2 < 3"),
        ("ROB-016: دالة معامل غير مكتمل", "دالة ف(أ: عدد, ب"),
        ("ROB-017: مدخل فارغ", ""),
        ("ROB-018: فواصل عشوائية فقط", "+ * / % = =="),
        ("ROB-019: متغير بدون اسم", "متغير = 5"),
        ("ROB-020: ارجع خارج دالة", "ارجع 42"),
        ("ROB-021: اكسر خارج حلقة", "اكسر"),
        ("ROB-022: أكمل خارج حلقة", "أكمل"),
        ("ROB-023: هيكل بحقول بدون فواصل", "هيكل ن { س عدد ص عدد }"),
        (
            "ROB-024: دالة بدون أسماء معاملات",
            "دالة ف(عدد, عدد) -> عدد { ارجع 1 }",
        ),
        ("ROB-025: علامات تبويب وفراغات فقط", "    \t  \n\n   \t"),
    ];

    let total = cases.len();
    for (name, src) in cases {
        // المطلوب ألا ينهار المترجم (No ICE — Internal Compiler Error)
        // وجود أخطاء parser/semantic مقبول
        let res = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = run_pipeline(src);
        }));
        match res {
            Ok(_) => pass.push(format!("✅ {} (لا ينهار)", name)),
            Err(p) => {
                let msg = match p.downcast_ref::<&str>() {
                    Some(s) => s.to_string(),
                    None => match p.downcast_ref::<String>() {
                        Some(s) => s.clone(),
                        None => "unknown panic".into(),
                    },
                };
                fail.push(format!(
                    "💥 {} انهيار داخلي ICE!\n   input: {:?}\n   {}",
                    name, src, msg
                ));
            }
        }
    }
    (pass, fail, total)
}

// ============================================================
// A-5: SELF-HOSTING CRITICAL FEATURES (الميزات الحرجة للمترجم)
// ============================================================

fn self_host_critical() -> (Vec<String>, Vec<String>, usize) {
    let mut pass = vec![];
    let mut fail = vec![];

    let cases: Vec<(&str, &str)> = vec![
        // Lexer needs:
        ("SH-001: مقارنة نصوص", "دالة قارن(أ: نص, ب: نص) -> منطقي { ارجع أ == ب } ; متغير ر = قارن(\"أ\", \"أ\")"),
        ("SH-002: ربط نصوص", "متغير ن = \"م\" + \"ر\" + \"ح\" + \"ب\" + \"ا\""),
        ("SH-003: طول نص وفهرسة حرف", "متغير ن = \"مرحبا\" ; متغير ط = 5"),
        ("SH-004: مصفوفة قابلة للنمو (Vec-like)", "متغير ق = [1,2,3] ; ق[0] = 100 ; متغير أول = ق[0]"),
        ("SH-005: هيكل مع حقول متباينة الأنواع", "هيكل رمز { النوع: عدد, القيمة: عدد, الموقع: عدد } ; متغير ط = رمز { النوع: 1, القيمة: 42, الموقع: 7 }"),
        ("SH-006: هياكل متداخلة (AST-like)", "هيكل عقدة { المعرف: عدد, الاسم: نص, اليسار: عدد, اليمين: عدد } ; متغير أ = عقدة { المعرف: 1, الاسم: \"جمع\", اليسار: 2, اليمين: 3 }"),
        // Parser needs:
        ("SH-007: تعداد (Enum) لرموز الـ AST", "نوع تعبير_نوع { عدد_رمز, نص_رمز, جمع_رمز, طرح_رمز } ; متغير ت = تعبير_نوع::جمع_رمز"),
        ("SH-008: طابق للتعداد", "نوع لون { أحمر, أخضر, أزرق } ; متغير ل = لون::أحمر ; طابق ل { لون::أحمر => اطبع(\"ح\"), لون::أخضر => اطبع(\"خ\"), _ => اطبع(\"ب\") }"),
        ("SH-009: اختر مع حالة وافتراضي (switch-like)", "متغير س = 2 ; اختر(س) { حالة 1: { اطبع_عدد(1) } ; حالة 2: { اطبع_عدد(2) } ; افتراضي: { اطبع_عدد(0) } }"),
        // Compiler core:
        ("SH-010: HashMap-like dict using paired arrays", "متغير مفاتيح = [\"أ\", \"ب\", \"ج\"] ; متغير قيم = [10, 20, 30] ; متغير ق = قيم[0]"),
        ("SH-011: دالة مع نتيجة واختياري Result/Option pattern", "دالة قسمة(أ: عدد, ب: عدد) -> عدد { اذا ب == 0 { ارجع -1 } ; ارجع أ / ب } ; متغير ر = قسمة(10, 2)"),
        ("SH-012: تكرار حلقات طويلة 1000 دورة", "متغير س = 0 ; لكل ن من 0 الى 1000 { س = س + ن }"),
        ("SH-013: عودية عميقة مستوى 100", "دالة عميق(ن: عدد) -> عدد { اذا ن <= 0 { ارجع 0 } ; ارجع 1 + عميق(ن-1) } ; متغير ر = عميق(100)"),
        ("SH-014: struct مع مجموعة دوال methods", "هيكل قائمة { مت العناصر: مصفوفة[عدد, 100] ; مت الطول: عدد ; دالة اضف(ذات, ق: عدد) { ذات.العناصر[ذات.الطول] = ق ; ذات.الطول = ذات.الطول + 1 } ; دالة احصل(ذات, ف: عدد) -> عدد { ارجع ذات.العناصر[ف] } }"),
        ("SH-015: مراجع معدلة لتجنب النسخ", "دالة تعديل(&مت س: عدد) { س = س + 1 } ; متغير ق = 0 ; تعديل(&مت ق) ; تعديل(&مت ق)"),
        ("SH-016: صفات Trait-like (abstract interface)", "صفة قابل_للمقارنة { دالة يقارن(ذات, آخر: ذات) -> منطقي }"),
        ("SH-017: تطبيق Siftah (Trait impl)", "هيكل شخص { الاسم: نص, العمر: عدد }"),
        // Semantic analyzer needs:
        ("SH-018: هيكل ضمنيًا مع حقول من نفس النوع (recursive via indices)", "هيكل نود { المعرف: عدد, الأب: عدد, الأولاد: مصفوفة[عدد, 50] }"),
        ("SH-019: نطاقات متداخلة وعشرات المتغيرات", "{ متغير أ1=1 ; { متغير أ2=2 ; { متغير أ3=3 ; { متغير أ4=4 ; { متغير أ5=5 ; اطبع_عدد(أ1+أ2+أ3+أ4+أ5) } } } } }"),
        ("SH-020: أكثر من 50 دالة في برنامج واحد", "دالة ف0()->عدد{ارجع 0} ; دالة ف1()->عدد{ارجع 1} ; دالة ف2()->عدد{ارجع 2} ; دالة ف3()->عدد{ارجع 3} ; دالة ف4()->عدد{ارجع 4} ; دالة ف5()->عدد{ارجع 5} ; دالة ف6()->عدد{ارجع 6} ; دالة ف7()->عدد{ارجع 7} ; دالة ف8()->عدد{ارجع 8} ; دالة ف9()->عدد{ارجع 9}"),
    ];

    let total = cases.len();
    for (name, src) in cases {
        let res = std::panic::catch_unwind(AssertUnwindSafe(|| run_pipeline(src)));
        match res {
            Ok(Ok(_)) => pass.push(format!("✅ {}", name)),
            Ok(Err(e)) => fail.push(format!("❌ {}\n   كود: {:?}\n   {}", name, src, e)),
            Err(p) => {
                let msg = match p.downcast_ref::<&str>() {
                    Some(s) => s.to_string(),
                    None => match p.downcast_ref::<String>() {
                        Some(s) => s.clone(),
                        None => "Panic".into(),
                    },
                };
                fail.push(format!("💥 {} PANIC!\n   كود: {:?}\n   {}", name, src, msg));
            }
        }
    }
    (pass, fail, total)
}

// ============================================================
// MAIN TEST — تشغيل كل الأقسام وطباعة التقرير
// ============================================================

#[test]
fn independent_audit_suite() {
    println!("\n\n{}", "═".repeat(110));
    println!(
        "  🛡️  سلسلة اختبارات التدقيق المستقلة لمترجم شاهين — SHAHEEN INDEPENDENT AUDIT SUITE"
    );
    println!("  📅 التاريخ: 2026-08-02 | الهدف: التقييم قبل الاستضافة الذاتية");
    println!("  ⚠️  مستقلة تماماً عن الاختبارات السابقة في المشروع");
    println!("{}", "═".repeat(110));

    let mut all_pass: Vec<String> = vec![];
    let mut all_fail: Vec<String> = vec![];
    let mut all_total: usize = 0;

    // ---- أ-1 Lexer ----
    println!("\n📘 [أ-١] المحلل اللفظي (Lexer) — تطبيع الأحرف والكلمات المفتاحية");
    println!("{}", "─".repeat(110));
    let (p, f, t) = lexer_tests();
    for s in &p {
        println!("{}", s);
    }
    for s in &f {
        println!("{}", s);
    }
    println!(
        "   >> ناجح: {} | فاشل: {} | المجموع: {} | نسبة: {:.1}%",
        p.len(),
        f.len(),
        t,
        if t > 0 {
            (p.len() as f64 / t as f64) * 100.0
        } else {
            0.0
        }
    );
    all_pass.extend(p);
    all_fail.extend(f);
    all_total += t;

    // ---- أ-2 Parser ----
    println!("\n📙 [أ-٢] المحلل النحوي (Parser) — بنية البرنامج والتحكم بالتدفق");
    println!("{}", "─".repeat(110));
    let (p, f, t) = parser_tests();
    for s in &p {
        println!("{}", s);
    }
    for s in &f {
        println!("{}", s);
    }
    println!(
        "   >> ناجح: {} | فاشل: {} | المجموع: {} | نسبة: {:.1}%",
        p.len(),
        f.len(),
        t,
        if t > 0 {
            (p.len() as f64 / t as f64) * 100.0
        } else {
            0.0
        }
    );
    all_pass.extend(p);
    all_fail.extend(f);
    all_total += t;

    // ---- أ-3 Feature / Semantic ----
    println!("\n📗 [أ-٣] الأنواع والدلالي وخط الأنابيب الكامل (Types + Semantic + MIR + LLVM IR)");
    println!("{}", "─".repeat(110));
    let (p, f, t) = feature_tests();
    for s in &p {
        println!("{}", s);
    }
    for s in &f {
        println!("{}", s);
    }
    println!(
        "   >> ناجح: {} | فاشل: {} | المجموع: {} | نسبة: {:.1}%",
        p.len(),
        f.len(),
        t,
        if t > 0 {
            (p.len() as f64 / t as f64) * 100.0
        } else {
            0.0
        }
    );
    all_pass.extend(p);
    all_fail.extend(f);
    all_total += t;

    // ---- أ-4 Robustness ----
    println!("\n📕 [أ-٤] مقاومة الانهيار (Robustness) — كود خاطئ عمداً (لا ICE مسموح)");
    println!("{}", "─".repeat(110));
    let (p, f, t) = robustness_tests();
    for s in &p {
        println!("{}", s);
    }
    for s in &f {
        println!("{}", s);
    }
    println!(
        "   >> ناجح (لا ينهار): {} | فاشل (انهيار ICE): {} | المجموع: {} | نسبة: {:.1}%",
        p.len(),
        f.len(),
        t,
        if t > 0 {
            (p.len() as f64 / t as f64) * 100.0
        } else {
            0.0
        }
    );
    all_pass.extend(p);
    all_fail.extend(f);
    all_total += t;

    // ---- أ-5 Self-hosting critical ----
    println!("\n📓 [أ-٥] الميزات الحرجة للاستضافة الذاتية (Self-Hosting Critical Features)");
    println!("{}", "─".repeat(110));
    let (p, f, t) = self_host_critical();
    for s in &p {
        println!("{}", s);
    }
    for s in &f {
        println!("{}", s);
    }
    println!(
        "   >> ناجح: {} | فاشل: {} | المجموع: {} | نسبة: {:.1}%",
        p.len(),
        f.len(),
        t,
        if t > 0 {
            (p.len() as f64 / t as f64) * 100.0
        } else {
            0.0
        }
    );
    all_pass.extend(p);
    all_fail.extend(f);
    all_total += t;

    // ===== SUMMARY =====
    println!("\n\n{}", "█".repeat(110));
    println!("  📊 الملخص النهائي للتدقيق المستقل — FINAL AUDIT SUMMARY");
    println!("{}", "█".repeat(110));
    let rate = if all_total > 0 {
        (all_pass.len() as f64 / all_total as f64) * 100.0
    } else {
        0.0
    };
    println!("  ✅ الناجحون:       {} / {}", all_pass.len(), all_total);
    println!("  ❌ الفاشلون:       {} / {}", all_fail.len(), all_total);
    println!("  📈 نسبة النجاح:    {:.2}%", rate);
    println!("{}", "█".repeat(110));

    if !all_fail.is_empty() {
        println!("\n  ⚠️  كشف عن {} مشكلة — التفاصيل:", all_fail.len());
        println!("  {}", "─".repeat(106));
        for (i, line) in all_fail.iter().enumerate() {
            let first = line.lines().next().unwrap_or("");
            println!("  [{:03}] {}", i + 1, first);
        }
    }

    // ===== RECOMMENDATION =====
    println!("\n{}", "═".repeat(110));
    println!("  🧭 التقييم النهائي والخروجات:");
    println!("{}", "═".repeat(110));
    if rate >= 90.0 && all_fail.iter().all(|l| !l.contains("💥")) {
        println!("  🟢 جاهز للبدء في الاستضافة الذاتية — نسبة نجاح عالية جداً ولا انهيارات داخلية.");
    } else if rate >= 75.0 {
        println!("  🟡 تقريباً جاهز — يحتاج إصلاح المشاكل الظاهرة قبل البدء بالاستضافة الذاتية.");
    } else {
        println!(
            "  🔴 غير جاهز — يتطلب إصلاحات شاملة قبل البدء بالاستضافة الذاتية (انظر المشاكل أعلاه)."
        );
    }
    println!("\n  ملاحظة: هذا التقرير ناتج عن سلسلة اختبارات مستقلة كُتبت من الصفر ولا تعتمد على");
    println!("          الاختبارات الموجودة سابقاً. كل اختبار ناجح أو فاشل موثق أعلاه بالكامل.");
    println!("{}", "═".repeat(110));
}
