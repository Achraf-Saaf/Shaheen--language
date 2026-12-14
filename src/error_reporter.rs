// ═══════════════════════════════════════════════════════════════════════
// نظام التقارير الشاملة للأخطاء - مترجم شاهين
// Clean Arabic Error Reporting System
// ═══════════════════════════════════════════════════════════════════════

use crate::ast::{Position, Span};
use crate::semantic::{SemanticError, SemanticErrorType};
use std::collections::HashMap;

// ═══════════════════════════════════════════════════════════════════════
// Error Codes
// ═══════════════════════════════════════════════════════════════════════

pub struct ErrorCode {
    pub code: &'static str,
    pub title: &'static str,
    pub explanation: &'static str,
}

impl ErrorCode {
    fn from_error_type(et: &SemanticErrorType) -> Self {
        match et {
            SemanticErrorType::UndefinedVariable => ErrorCode {
                code: "E001",
                title: "متغير غير معرف",
                explanation: "في لغة شاهين، يجب تعريف المتغيرات باستخدام keyword 'متغير' قبل استخدامها",
            },
            SemanticErrorType::AlreadyDefined => ErrorCode {
                code: "E002", 
                title: "اسم مكرر",
                explanation: "لا يمكنك تعريف متغير او دالة بنفس الاسم في نفس النطاق",
            },
            SemanticErrorType::TypeMismatch => ErrorCode {
                code: "E003",
                title: "عدم تطابق الانواع",
                explanation: "الانواع في شاهين: عدد (integer)، نص (string)، منطقي (bool)\nاستخدم 'كـ' للتحويل: كـ_عدد(نص)",
            },
            SemanticErrorType::InvalidOperation => ErrorCode {
                code: "E004",
                title: "عملية غير صالحة",
                explanation: "العمليات الحسابية: + - * / %\nعمليات المقارنة: == != < > <=",
            },
            SemanticErrorType::InvalidArgument => ErrorCode {
                code: "E005",
                title: "وسيط غير صالح",
                explanation: "تحقق من عدد وانواع الوسيطات",
            },
            SemanticErrorType::ReturnOutsideFunction => ErrorCode {
                code: "E006",
                title: "ارجع خارج دالة",
                explanation: "داله جمع(أ, ب) { ارجع أ + ب }",
            },
            SemanticErrorType::InvalidBreak => ErrorCode {
                code: "E007",
                title: "كسر خارج حلقة",
                explanation: "لـ س في 1..10 { إذا س == 5 { كسر } }",
            },
            SemanticErrorType::InvalidContinue => ErrorCode {
                code: "E008",
                title: "استمر خارج حلقة", 
                explanation: "لـ س في 1..10 { إذا س % 2 == 0 { استمر } }",
            },
            SemanticErrorType::OwnershipError => ErrorCode {
                code: "E009",
                title: "خطأ ملكية",
                explanation: "استخدم '&' للاشارة: داله طباعة(نص: &نص)",
            },
            // `AO-E30003-DIAGNOSTIC-CONTRACT-01`: the two cases that used to share the
            // ownership code. `UnknownFunction` is a user-facing resolution error;
            // `OwnershipSignatureMissing` is a compiler-internal registration gap and
            // must never be shown as a user mistake.
            SemanticErrorType::UnknownFunction => ErrorCode {
                code: "E014",
                title: "دالة غير معروفة",
                explanation: "لا يوجد تعريف بهذا الاسم في البرنامج ولا في المكتبة القياسية: تحقّق من الإملاء ومن أن الدالة مُعرَّفة قبل الاستدعاء",
            },
            // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: the name IS declared in the
            // standard library; this build just has no implementation behind it.
            // Saying "unknown function" would tell the user to fix a spelling that
            // is already correct.
            SemanticErrorType::UnsupportedStdlibOperation => ErrorCode {
                code: "E024",
                title: "عملية غير مدعومة من المكتبة القياسية",
                explanation: "الاسم معلَن في المكتبة القياسية لكن لا تنفيذ مسجَّل له في هذه النسخة من المترجم: لا يمكن استعماله قبل إضافته، وهذا ليس خطأ في كتابة الاسم",
            },
            SemanticErrorType::OwnershipSignatureMissing => ErrorCode {
                code: "E300",
                title: "توقيع ملكية مفقود",
                explanation: "خطأ داخلي في المترجم: دالة مُكتشَفة بلا توقيع ملكية مسجَّل. هذا ليس خطأً في برنامج المستخدم",
            },
            // New error types
            SemanticErrorType::CannotDereference => ErrorCode {
                code: "E010",
                title: "لا يمكن فك الاستعارة",
                explanation: "فك الاستعارة (*) يعمل فقط على المؤشرات\nالمؤشرات تنشأ باستخدام '&'",
            },
            SemanticErrorType::InvalidTypeCast => ErrorCode {
                code: "E011",
                title: "تحويل نوع غير صالح",
                explanation: "استخدم 'كـ' للتحويل بين الأنواع المتوافقة",
            },
            SemanticErrorType::OptionalUnwrapRequired => ErrorCode {
                code: "E012",
                title: "تحتاج فك Optional",
                explanation: "للوصول إلى قيمة من Optional، استخدم match أو some()",
            },
            SemanticErrorType::InvalidIndex => ErrorCode {
                code: "E013",
                title: "فهرس غير صالح",
                explanation: "الفهرس يجب أن يكون عدداً صحيحاً",
            },
            SemanticErrorType::IndexOutOfBounds => ErrorCode {
                code: "E014",
                title: "خارج حدود المصفوفة",
                explanation: "الفهرس يجب أن يكون بين 0 وطول المصفوفة - 1",
            },
            SemanticErrorType::DivisionByZero => ErrorCode {
                code: "E015",
                title: "قسمة على صفر",
                explanation: "لا يمكن القسمة على صفر، تحقق من المقسوم عليه",
            },
            SemanticErrorType::InvalidFunctionCall => ErrorCode {
                code: "E016",
                title: "استدعاء دالة غير صالح",
                explanation: "تأكد من اسم الدالة وعدد الوسيطات",
            },
            SemanticErrorType::MissingReturnValue => ErrorCode {
                code: "E017",
                title: "قيمة الإرجاع مفقودة",
                explanation: "الدالة المعرفة بنوع إرجاع تحتاج ارجع قيمة",
            },
            SemanticErrorType::InvalidSwitch => ErrorCode {
                code: "E018",
                title: "جملة اختيار غير صالحة",
                explanation: "تأكد من صحة شروط وهيكل جملة الاختيار (Switch/Match)",
            },
            SemanticErrorType::DuplicateCase => ErrorCode {
                code: "E019",
                title: "حالة مكررة",
                explanation: "لا يمكنك تكرار نفس الحالة في جملة الاختيار (Switch/Match)",
            },
            SemanticErrorType::DuplicateImpl => ErrorCode {
                code: "E020",
                title: "تطبيق مكرر للصفة",
                explanation: "لا يمكن تطبيق الصفة أكثر من مرة على نفس النوع",
            },
            // Catch-all for Other variants
            SemanticErrorType::Other(_) => ErrorCode {
                code: "E999",
                title: "خطأ",
                explanation: "حدث خطأ في التحليل الدلالي",
            },
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Suggestions
// ═══════════════════════════════════════════════════════════════════════

pub struct ShahinSuggestions {
    suggestions:
        HashMap<SemanticErrorType, Vec<(&'static str, &'static str, Option<&'static str>)>>,
}

impl ShahinSuggestions {
    pub fn new() -> Self {
        let mut db = Self {
            suggestions: HashMap::new(),
        };

        db.suggestions.insert(
            SemanticErrorType::UndefinedVariable,
            vec![
                (
                    "تعريف المتغير",
                    "قد تقصد تعريف هذا المتغير؟",
                    Some("متغير س = 10"),
                ),
                ("تصحيح الاسم", "تحقق من صحة اسم المتغير", None),
            ],
        );

        db.suggestions.insert(
            SemanticErrorType::AlreadyDefined,
            vec![(
                "اسم مختلف",
                "استخدم اسما مختلفا",
                Some("متغير س = 10\nمتغير ص = 20"),
            )],
        );

        db.suggestions.insert(
            SemanticErrorType::TypeMismatch,
            vec![
                (
                    "تحويل النوع",
                    "استخدم 'كـ' لتحويل النوع",
                    Some("كـ_عدد(نص)\nكـ_نص(عدد)"),
                ),
                ("تعريف النوع", "حدد النوع صراحة", Some("متغير س: عدد = 10")),
            ],
        );

        db.suggestions.insert(
            SemanticErrorType::InvalidOperation,
            vec![("العمليات", "+ - * / % للارقام", Some("أ + ب - ج * د"))],
        );

        db.suggestions.insert(
            SemanticErrorType::InvalidArgument,
            vec![(
                "تحقق من الوسيطات",
                "عدد او نوع الوسيطات غير صحيح",
                Some("داله جمع(أ, ب) { ... }"),
            )],
        );

        db.suggestions.insert(
            SemanticErrorType::ReturnOutsideFunction,
            vec![(
                "تعريف دالة",
                "استخدم 'داله'",
                Some("داله جمع(أ, ب) { ارجع أ + ب }"),
            )],
        );

        db.suggestions.insert(
            SemanticErrorType::InvalidBreak,
            vec![(
                "كسر في حلقة",
                "'كسر' للخروج",
                Some("لـ س في 1..10 { ... كسر }"),
            )],
        );

        db.suggestions.insert(
            SemanticErrorType::InvalidContinue,
            vec![(
                "استمر في حلقة",
                "'استمر' لتخطي",
                Some("لـ س في 1..10 { ... استمر }"),
            )],
        );

        db.suggestions.insert(
            SemanticErrorType::OwnershipError,
            vec![
                (
                    "الاستعارة المشتركة",
                    "استخدم & للقراءة فقط",
                    Some("مرجع = &متغير"),
                ),
                (
                    "الاستعارة المتغيرة",
                    "استخدم &mut للتعديل",
                    Some("مرجع_متغير = &mut متغير"),
                ),
                (
                    "نسخ القيمة",
                    "لأنواع بسيطة يُنسخ تلقائياً",
                    Some("متغير ص = س  // يُنسخ"),
                ),
            ],
        );

        // New error type suggestions
        db.suggestions.insert(
            SemanticErrorType::CannotDereference,
            vec![
                ("إنشاء مؤشر", "استخدم & لإنشاء مؤشر", Some("مؤشر = &متغير")),
                (
                    "فك المؤشر",
                    "* يعمل على المؤشرات فقط",
                    Some("متغير 值 = *مؤشر"),
                ),
            ],
        );

        db.suggestions.insert(
            SemanticErrorType::OptionalUnwrapRequired,
            vec![
                (
                    "استخدم match",
                    "فك Optional باستخدام match",
                    Some("طابق خيار { بعض(قيمة) => ..., لا_شئ => ... }"),
                ),
                (
                    "استخدم some()",
                    "تحقق من وجود القيمة",
                    Some("إذا some(قيمة) { ... }"),
                ),
            ],
        );

        db.suggestions.insert(
            SemanticErrorType::IndexOutOfBounds,
            vec![
                ("فهرس صحيح", "الفهرس يبدأ من 0", Some("أرقام[0] لأول عنصر")),
                (
                    "اطلب الطول",
                    "استخدم مصفوفة.طول()",
                    Some("الطول = أرقام.طول()"),
                ),
            ],
        );

        db.suggestions.insert(
            SemanticErrorType::DivisionByZero,
            vec![(
                "تحقق من المقسوم",
                "لا تقسم على صفر",
                Some("إذا مقام != 0 { أ / مقام }"),
            )],
        );

        db
    }

    pub fn get(
        &self,
        et: &SemanticErrorType,
    ) -> &[(&'static str, &'static str, Option<&'static str>)] {
        self.suggestions
            .get(et)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

impl Default for ShahinSuggestions {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Keywords for suggestions
// ═══════════════════════════════════════════════════════════════════════

pub struct ShahinKeywords {
    keywords: Vec<(&'static str, &'static str)>,
}

impl ShahinKeywords {
    pub fn new() -> Self {
        Self {
            keywords: vec![
                ("متغير", "تعريف متغير"),
                ("داله", "تعريف دالة"),
                ("اذا", "شرط if"),
                ("والا", "else"),
                ("بينما", "while"),
                ("لـ", "for"),
                ("كسر", "break"),
                ("استمر", "continue"),
                ("ارجع", "return"),
                ("عدد", "نوع"),
                ("نص", "نوع"),
                ("منطقي", "نوع"),
                ("كـ", "تحويل"),
                ("اطبع", "print"),
            ],
        }
    }

    pub fn find_similar(&self, name: &str) -> Vec<String> {
        let mut results = Vec::new();
        let lower = name.to_lowercase();
        for (kw, desc) in &self.keywords {
            if kw.contains(&lower) || lower.contains(kw) {
                results.push(format!("{} ({})", kw, desc));
            }
        }
        results.truncate(3);
        results
    }
}

impl Default for ShahinKeywords {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Main Error Reporter
// ═══════════════════════════════════════════════════════════════════════

pub struct ErrorReporter {
    source: String,
    filename: String,
    suggestions: ShahinSuggestions,
    keywords: ShahinKeywords,
    known_names: Vec<String>,
}

impl ErrorReporter {
    pub fn new(source: &str, filename: &str) -> Self {
        Self {
            source: source.to_string(),
            filename: filename.to_string(),
            suggestions: ShahinSuggestions::new(),
            keywords: ShahinKeywords::new(),
            known_names: Vec::new(),
        }
    }

    pub fn add_known_names(&mut self, names: Vec<String>) {
        self.known_names = names;
    }

    fn get_line(&self, line_num: usize) -> Option<&str> {
        self.source.lines().nth(line_num.saturating_sub(1))
    }

    pub fn print_error(&mut self, error: &SemanticError) {
        let ec = ErrorCode::from_error_type(&error.error_type);

        eprintln!();
        eprintln!("============================================================");
        eprintln!("  [{}] {}", ec.code, ec.title);
        eprintln!("============================================================");

        // Location with code snippet
        if let Some(span) = &error.span {
            eprintln!();
            eprintln!(
                "  --> {}:{}:{}",
                self.filename, span.start.line, span.start.column
            );

            // Previous line
            if span.start.line > 1 {
                if let Some(prev) = self.get_line(span.start.line - 1) {
                    eprintln!("   | {}", prev);
                }
            }

            // Error line
            if let Some(curr) = self.get_line(span.start.line) {
                eprintln!("{:>4} | {}", span.start.line, curr);

                // Underline
                let col = span.start.column.saturating_sub(1);
                let spaces = " ".repeat(col);
                eprintln!(
                    "   | {}{}",
                    spaces,
                    "^".repeat(span.end.column.saturating_sub(span.start.column).max(1))
                );
            }

            // Next line
            if let Some(next) = self.get_line(span.start.line + 1) {
                eprintln!("{:>4} | {}", span.start.line + 1, next);
            }

            eprintln!("   |");
        }

        // Message
        if !error.message.is_empty() {
            eprintln!();
            eprintln!("  = : {}", error.message);
        }

        // Explanation
        eprintln!();
        eprintln!("  لماذا حدث هذا:");
        for line in ec.explanation.lines() {
            eprintln!("    {}", line);
        }

        // Suggestions
        eprintln!();
        eprintln!("  الاقتراحات:");

        let suggs = self.suggestions.get(&error.error_type);
        for (title, desc, example) in suggs {
            eprintln!();
            eprintln!("    • {}", title);
            eprintln!("      {}", desc);
            if let Some(ex) = example {
                eprintln!("      مثال: {}", ex);
            }
        }

        // Similar keywords
        if let Some(word) = extract_quoted(&error.message) {
            let similar = self.keywords.find_similar(&word);
            if !similar.is_empty() {
                eprintln!();
                eprintln!("  هل تقصد؟ {}", similar.join(", "));
            }
        }

        eprintln!();
        eprintln!("============================================================");
    }

    pub fn print_all_errors(&mut self, errors: &[SemanticError]) {
        if errors.is_empty() {
            return;
        }

        eprintln!();
        eprintln!("########################################################");
        eprintln!("#           تقرير الاخطاء - مترجم شاهين                  #");
        eprintln!("########################################################");
        eprintln!();

        for error in errors {
            self.print_error(error);
        }

        // Summary
        let word = if errors.len() == 1 {
            "خطأ واحد"
        } else {
            "اخطاء"
        };
        eprintln!("########################################################");
        eprintln!("  ملخص: وجده {} {}", errors.len(), word);
        eprintln!("########################################################");
    }

    pub fn print_parser_errors(&mut self, errors: &[String]) {
        if errors.is_empty() {
            return;
        }

        eprintln!();
        eprintln!("########################################################");
        eprintln!("#        اخطاء التحليل اللغوي - مترجم شاهين           #");
        eprintln!("########################################################");

        for (i, err) in errors.iter().enumerate() {
            eprintln!();
            eprintln!("[P{:03}] Error: {}", i + 1, err);
        }

        eprintln!();
        eprintln!("########################################################");
        let word = if errors.len() == 1 {
            "خطأ"
        } else {
            "اخطاء"
        };
        eprintln!("  ملخص: وجده {} {}", errors.len(), word);
        eprintln!("########################################################");
    }

    pub fn print_success(&self, source: &str, filename: &str) {
        let lines = source.lines().count();

        eprintln!();
        eprintln!("########################################################");
        eprintln!("#              تم التجميع بنجاح!                        #");
        eprintln!("########################################################");
        eprintln!();
        eprintln!("    الاسطر: {}", lines);
        eprintln!("    الملف: {}", filename);
        eprintln!();
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Helper Functions
// ═══════════════════════════════════════════════════════════════════════

fn extract_quoted(s: &str) -> Option<String> {
    let start = s.find('\'')?;
    let rest = &s[start + 1..];
    let end = rest.find('\'')?;
    Some(rest[..end].to_string())
}

pub fn make_error_at(
    msg: impl Into<String>,
    et: SemanticErrorType,
    line: usize,
    col: usize,
) -> SemanticError {
    SemanticError {
        message: msg.into(),
        span: Some(Span {
            start: Position { line, column: col },
            end: Position {
                line,
                column: col + 1,
            },
        }),
        error_type: et,
    }
}

pub fn print_welcome_standalone() {
    println!();
    println!("مترجم شاهين v0.1.0");
    println!();
}

pub fn print_success_simple(source: &str, filename: &str) {
    let lines = source.lines().count();
    println!();
    println!("✓ Compilation successful!");
    println!("  Lines: {}", lines);
    println!("  File: {}", filename);
    println!();
}
