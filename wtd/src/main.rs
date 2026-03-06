pub mod ast;
pub mod lexer;
pub mod parser;
pub mod semantic;
pub mod serializer;
pub mod token;
pub mod visitor;
pub mod qamar;
pub mod error_reporter;

use lexer::Lexer;
use parser::Parser;
use semantic::SemanticAnalyzer;
use serializer::{program_to_json, validate_ast, ASTStats};
use qamar::{generate_ir_from_program, compile_ir_to_exe, run_exe};
use error_reporter::ErrorReporter;

use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let input = if args.len() > 1 {
        std::fs::read_to_string(&args[1]).expect("فشل قراءة الملف")
    } else {
        std::fs::read_to_string("test_structs.sha").unwrap_or_else(|_| {
            r#"
            اطبع("--- اختبار الهياكل والطرق (افتراضي) ---")
            هيكل نقطة { س: عدد, ص: عدد }
            دالة ابدأ() {
                متغير ن = نقطة { س: 1, ص: 2 }
                اطبع(ن.س)
            }
            ابدأ()
            "#.to_string()
        })
    };

    println!("========================================");
    println!("      مترجم لغة شاهين (Shahin Compiler)");
    println!("========================================");
    println!();
    println!("الكود المصدر:");
    println!("{}", input);
    println!("---");

    // التحليل النحوي (Lexing + Parsing)
    println!("1️⃣  جاري التحليل النحوي...");
    let l = Lexer::new(&input);
    let mut p = Parser::new(l);
    let program = p.parse_program();

    let mut reporter = ErrorReporter::new(&input, &args.get(1).cloned().unwrap_or_else(|| "[مدخل]".to_string()));

    if p.errors().len() != 0 {
        println!("❌ واجه المحلل النحوي أخطاء:");
        reporter.print_parser_errors(p.errors());
        return;
    }
    println!("✅ تم بناء شجرة النحو (AST) بنجاح!");
    println!("   الجمل الموجودة: {}", program.statements.len());

    // التحقق من صحة الشجرة
    println!();
    println!("2️⃣  جاري التحقق من صحة الشجرة...");
    match validate_ast(&program) {
        Ok(_) => println!("✅ الشجرة سليمة!"),
        Err(errors) => {
            println!("❌ أخطاء في الشجرة:");
            for e in errors {
                println!("  - {}", e);
            }
        }
    }

    // إحصائيات الشجرة
    let stats = ASTStats::analyze(&program);
    println!();
    println!("📊 إحصائيات الشجرة:");
    println!("   - عدد الجمل: {}", stats.statement_count);
    println!("   - عدد التعبيرات: {}", stats.expression_count);
    println!("   - عدد الدوال: {}", stats.function_count);
    println!("   - عدد الهياكل: {}", stats.struct_count);
    println!("   - عدد المتغيرات: {}", stats.variable_count);
    println!("   - عمق الشجرة: {}", stats.depth);

    // تحويل إلى JSON
    println!();
    println!("3️⃣  تمثيل الشجرة بصيغة JSON:");
    let json = program_to_json(&program);
    // Show first 500 chars (use char boundaries for Unicode safety)
    if json.len() > 500 {
        match json.char_indices().nth(500) {
            Some((idx, _)) => println!("{}...", &json[..idx]),
            None => println!("{}", json),
        }
    } else {
        println!("{}", json);
    }
    println!("-----------------------------------------");

    // التحقق الدلالي (Semantic Analysis)
    println!();
    println!("4️⃣  جاري التحليل الدلالي (Type Checking + Scopes)...");
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&program);

    if analyzer.errors().len() > 0 {
        println!();
        println!("❌ أخطاء التحليل الدلالي:");
        reporter.print_all_errors(analyzer.errors());
        return;
    }
    println!("✅ الكود سليم دلالياً!");

    // توليد كود LLVM IR
    println!();
    println!("5️⃣  جاري توليد كود LLVM IR (باستخدام قمر النصي)...");
    
    // استخدام المولد الجديد الذي يمر على الـ AST
    let ir_code = generate_ir_from_program(&program, "Shahin_module", Some(&mut analyzer));

    println!();
    println!("--- كود LLVM IR ---");
    if ir_code.chars().count() > 5000 {
        let truncated: String = ir_code.chars().take(5000).collect();
        println!("{}...", truncated);
    } else {
        println!("{}", ir_code);
    }
    println!("-----------------------------------------");

    // تجميع وتشغيل البرنامج
    println!();
    println!("6️⃣  جاري تجميع البرنامج...");
    
    // تجميع الـ IR إلى ملف تنفيذي
    let exe_path = "output.exe";
    match compile_ir_to_exe(&ir_code, exe_path, false) {
        Ok(_) => {
            println!("✅ تم تجميع الملف التنفيذي بنجاح!");
            
            // تشغيل البرنامج
            println!();
            println!("📺 مخرجات البرنامج:");
            println!("==================");
            match run_exe(exe_path) {
                Ok(output) => {
                    println!("{}", output);
                },
                Err(e) => {
                    println!("❌ خطأ في التشغيل: {}", e);
                }
            }
            println!("==================");
        },
        Err(e) => {
            println!("❌ خطأ في التجميع: {}", e);
        }
    }
    
    println!();
    println!("========================================");
    println!("         اكتمل التحليل بنجاح!");
    println!("========================================");
}
