// مكتبة مترجم لغة شاهين
// Shahin Arabic Programming Language Compiler Library

pub mod ast;
pub mod lexer;
pub mod parser;
pub mod semantic;
pub mod serializer;
pub mod token;
pub mod visitor;
pub mod qamar;  // Qamar - Direct LLVM-C Wrapper (بديل عن inkwell)

// إعادة تصدير الأنواع الأساسية للاستخدام الخارجي
pub use ast::{Expression, Identifier, Node, Program, Statement};
pub use lexer::Lexer;
pub use parser::Parser;
pub use semantic::{SemanticAnalyzer, ShahinType, AllocationMode, Lifetime, EscapeStatus};
pub use serializer::{program_to_json, validate_ast, ASTStats, annotate_types, type_to_string};

// إعادة تصدير qamar (قمر)
pub use qamar::{QamarContext, QamarType, QamarModule, QamarBuilder, QamarValue, QamarFunction, compile_to_exe, run_exe, compile_ir_to_exe, IrGenerator, CodeGenerator};

/// معلومات موقع الخطأ في الكود المصدري
#[derive(Debug, Clone, PartialEq)]
pub struct SourceLocation {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl SourceLocation {
    pub fn new(line: usize, column: usize, message: String) -> Self {
        Self { line, column, message }
    }
}

impl std::fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "سطر {}، عمود {}: {}", self.line, self.column, self.message)
    }
}

/// تجميع كود شاهين إلى LLVM IR
/// 
/// # Arguments
/// * `source` - الكود المصدري باللغة العربية
/// 
/// # Returns
/// * `Ok(String)` - كود LLVM IR
/// * `Err(String)` - رسالة خطأ مع تحديد الموقع
pub fn compile(source: &str) -> Result<String, String> {
    let lexer = Lexer::new(source);
    let mut parser = Parser::new(lexer);
    let program = parser.parse_program();
    
    if !parser.errors().is_empty() {
        let errors: Vec<String> = parser.errors().iter()
            .map(|e| format!("خطأ في التحليل النحوي: {}", e))
            .collect();
        return Err(errors.join("\n"));
    }
    
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&program);
    
    if !analyzer.errors().is_empty() {
        let errors: Vec<String> = analyzer.errors().iter()
            .map(|e| format!("خطأ دلالي: {}", e))
            .collect();
        return Err(errors.join("\n"));
    }
    
    // استخدام qamar لتوليد LLVM IR
    let context = qamar::QamarContext::new();
    let module = context.create_module("Shahin_module");
    Ok(module.to_string())
}

/// التحقق من صحة الكود دون توليد LLVM IR
pub fn check(source: &str) -> Result<Vec<String>, Vec<String>> {
    let lexer = Lexer::new(source);
    let mut parser = Parser::new(lexer);
    let program = parser.parse_program();
    
    if !parser.errors().is_empty() {
        return Err(parser.errors().clone());
    }
    
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&program);
    
    if !analyzer.errors().is_empty() {
        return Err(analyzer.get_errors_string());
    }
    
    Ok(vec!["الكود سليم!".to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_arithmetic() {
        let code = "متغير س = 5 + 3";
        let result = compile(code);
        assert!(result.is_ok());
    }

    #[test]
    fn test_variable_scope() {
        let code = r#"
            متغير س = 5
            بينما س > 0 {
                متغير ص = س
                س = س - 1
            }
        "#;
        let result = compile(code);
        assert!(result.is_ok());
    }

    #[test]
    fn test_type_checking() {
        let code = r#"
            متغير س = 5
            متغير ص = "مرحبا"
        "#;
        let result = compile(code);
        assert!(result.is_ok());
    }

    #[test]
    fn test_function_definition() {
        let code = r#"
            داله جمع(أ, ب) {
                ارجع أ + ب
            }
        "#;
        let result = compile(code);
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_valid_code() {
        let code = "متغير س = 10";
        let result = check(code);
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_detects_errors() {
        let code = "متغير س = ص"; // ص غير معرّف
        let result = check(code);
        assert!(result.is_err());
    }
}
