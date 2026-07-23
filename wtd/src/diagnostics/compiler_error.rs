// Gate 1.5: Compiler Reliability Framework
// Hierarchical Error Taxonomy with SHA Error Codes

use std::fmt;
use std::path::PathBuf;

/// SHA Error Code Format: SHA-XXXNNN
/// XXX = Stage (P=Parser, S=Semantic, M=MIR, L=LLVM, I=Internal)
/// NNN = Sequential number within stage
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShaErrorCode {
    /// Full error code (e.g., "SHA-P001")
    pub code: String,
    /// Stage identifier
    pub stage: ErrorStage,
    /// Sequential number
    pub number: usize,
}

impl ShaErrorCode {
    /// Create a new SHA error code
    pub fn new(stage: ErrorStage, number: usize) -> Self {
        let stage_char = match stage {
            ErrorStage::Lexer => 'L',
            ErrorStage::Parser => 'P',
            ErrorStage::Semantic => 'S',
            ErrorStage::MIR => 'M',
            ErrorStage::LLVM => 'L',
            ErrorStage::Internal => 'I',
        };
        let code = format!("SHA-{}{:03}", stage_char, number);
        ShaErrorCode { code, stage, number }
    }
    
    /// Parse error code from string
    pub fn parse(code: &str) -> Option<Self> {
        if !code.starts_with("SHA-") || code.len() != 8 {
            return None;
        }
        
        let stage_char = code.chars().nth(4)?;
        let number: usize = code[5..].parse().ok()?;
        
        let stage = match stage_char {
            'L' => ErrorStage::Lexer,
            'P' => ErrorStage::Parser,
            'S' => ErrorStage::Semantic,
            'M' => ErrorStage::MIR,
            'V' => ErrorStage::LLVM, // Use 'V' for LLVM to avoid conflict with Lexer
            'I' => ErrorStage::Internal,
            _ => return None,
        };
        
        Some(ShaErrorCode { code: code.to_string(), stage, number })
    }
}

impl fmt::Display for ShaErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code)
    }
}

/// Compiler stage where error occurred
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorStage {
    Lexer,
    Parser,
    Semantic,
    MIR,
    LLVM,
    Internal,
}

/// Hierarchical Compiler Error Taxonomy
#[derive(Debug, Clone)]
pub enum CompilerError {
    /// User-facing errors (user's fault)
    UserError(UserError),
    
    /// Internal compiler errors (compiler's fault)
    InternalCompilerError(InternalCompilerError),
    
    /// Recoverable errors (can continue compilation)
    RecoverableError(RecoverableError),
    
    /// Fatal errors (must stop compilation)
    FatalError(FatalError),
}

/// User-facing errors
#[derive(Debug, Clone)]
pub enum UserError {
    /// Lexer errors
    LexError(LexError),
    /// Parser errors
    ParseError(ParseError),
    /// Semantic errors
    SemanticError(SemanticError),
    /// Type errors
    TypeError(TypeError),
}

/// Lexer errors
#[derive(Debug, Clone)]
pub struct LexError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub suggestion: Option<String>,
}

/// Parser errors
#[derive(Debug, Clone)]
pub struct ParseError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub suggestion: Option<String>,
}

/// Semantic errors
#[derive(Debug, Clone)]
pub struct SemanticError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub suggestion: Option<String>,
}

/// Type errors
#[derive(Debug, Clone)]
pub struct TypeError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub suggestion: Option<String>,
    pub expected_type: Option<String>,
    pub found_type: Option<String>,
}

/// Internal compiler errors
#[derive(Debug, Clone)]
pub enum InternalCompilerError {
    /// Arena invariant violations
    ArenaInvariant(ArenaInvariant),
    /// MIR invariant violations
    MIRInvariant(MIRInvariant),
    /// Backend invariant violations
    BackendInvariant(BackendInvariant),
    /// Optimizer invariant violations
    OptimizerInvariant(OptimizerInvariant),
}

/// Arena invariant violations
#[derive(Debug, Clone)]
pub struct ArenaInvariant {
    pub code: ShaErrorCode,
    pub invariant: String,
    pub location: String,
    pub backtrace: Option<String>,
}

/// MIR invariant violations
#[derive(Debug, Clone)]
pub struct MIRInvariant {
    pub code: ShaErrorCode,
    pub invariant: String,
    pub location: String,
    pub backtrace: Option<String>,
}

/// Backend invariant violations
#[derive(Debug, Clone)]
pub struct BackendInvariant {
    pub code: ShaErrorCode,
    pub invariant: String,
    pub location: String,
    pub backtrace: Option<String>,
}

/// Optimizer invariant violations
#[derive(Debug, Clone)]
pub struct OptimizerInvariant {
    pub code: ShaErrorCode,
    pub invariant: String,
    pub location: String,
    pub backtrace: Option<String>,
}

/// Recoverable errors
#[derive(Debug, Clone)]
pub struct RecoverableError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub can_continue: bool,
}

/// Fatal errors
#[derive(Debug, Clone)]
pub struct FatalError {
    pub code: ShaErrorCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub reason: String,
}

/// Source span information
#[derive(Debug, Clone)]
pub struct SourceSpan {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub length: usize,
}

impl CompilerError {
    /// Get the error code
    pub fn code(&self) -> String {
        match self {
            CompilerError::UserError(UserError::LexError(e)) => e.code.to_string(),
            CompilerError::UserError(UserError::ParseError(e)) => e.code.to_string(),
            CompilerError::UserError(UserError::SemanticError(e)) => e.code.to_string(),
            CompilerError::UserError(UserError::TypeError(e)) => e.code.to_string(),
            CompilerError::InternalCompilerError(InternalCompilerError::ArenaInvariant(e)) => e.code.to_string(),
            CompilerError::InternalCompilerError(InternalCompilerError::MIRInvariant(e)) => e.code.to_string(),
            CompilerError::InternalCompilerError(InternalCompilerError::BackendInvariant(e)) => e.code.to_string(),
            CompilerError::InternalCompilerError(InternalCompilerError::OptimizerInvariant(e)) => e.code.to_string(),
            CompilerError::RecoverableError(e) => e.code.to_string(),
            CompilerError::FatalError(e) => e.code.to_string(),
        }
    }
    
    /// Get the error message
    pub fn message(&self) -> &str {
        match self {
            CompilerError::UserError(UserError::LexError(e)) => &e.message,
            CompilerError::UserError(UserError::ParseError(e)) => &e.message,
            CompilerError::UserError(UserError::SemanticError(e)) => &e.message,
            CompilerError::UserError(UserError::TypeError(e)) => &e.message,
            CompilerError::InternalCompilerError(InternalCompilerError::ArenaInvariant(e)) => &e.invariant,
            CompilerError::InternalCompilerError(InternalCompilerError::MIRInvariant(e)) => &e.invariant,
            CompilerError::InternalCompilerError(InternalCompilerError::BackendInvariant(e)) => &e.invariant,
            CompilerError::InternalCompilerError(InternalCompilerError::OptimizerInvariant(e)) => &e.invariant,
            CompilerError::RecoverableError(e) => &e.message,
            CompilerError::FatalError(e) => &e.message,
        }
    }
    
    /// Check if error is recoverable
    pub fn is_recoverable(&self) -> bool {
        matches!(self, CompilerError::RecoverableError(_))
    }
    
    /// Check if error is internal (ICE)
    pub fn is_internal(&self) -> bool {
        matches!(self, CompilerError::InternalCompilerError(_))
    }
    
    /// Check if error is fatal
    pub fn is_fatal(&self) -> bool {
        matches!(self, CompilerError::FatalError(_))
    }
}

impl fmt::Display for CompilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        let message = self.message();
        write!(f, "{}: {}", code, message)
    }
}

impl std::error::Error for CompilerError {}

/// Result type alias for compiler operations
pub type CompilerResult<T> = Result<T, CompilerError>;

#[allow(unused_macros)]
macro_rules! compiler_error {
    ($stage:expr, $number:expr, $message:expr) => {
        CompilerError::UserError(UserError::ParseError(ParseError {
            code: ShaErrorCode::new($stage, $number),
            message: $message.to_string(),
            span: None,
            suggestion: None,
        }))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha_error_code_creation() {
        let code = ShaErrorCode::new(ErrorStage::Parser, 1);
        assert_eq!(code.code, "SHA-P001");
        assert_eq!(code.stage, ErrorStage::Parser);
        assert_eq!(code.number, 1);
    }

    #[test]
    fn test_sha_error_code_parsing() {
        let code = ShaErrorCode::parse("SHA-P001").unwrap();
        assert_eq!(code.code, "SHA-P001");
        assert_eq!(code.stage, ErrorStage::Parser);
        assert_eq!(code.number, 1);
    }

    #[test]
    fn test_compiler_error_properties() {
        let error = CompilerError::UserError(UserError::ParseError(ParseError {
            code: ShaErrorCode::new(ErrorStage::Parser, 1),
            message: "Expected identifier".to_string(),
            span: None,
            suggestion: None,
        }));
        
        assert_eq!(error.code(), "SHA-P001");
        assert_eq!(error.message(), "Expected identifier");
        assert!(!error.is_recoverable());
        assert!(!error.is_internal());
        assert!(!error.is_fatal());
    }

    #[test]
    fn test_internal_compiler_error() {
        let error = CompilerError::InternalCompilerError(InternalCompilerError::ArenaInvariant(ArenaInvariant {
            code: ShaErrorCode::new(ErrorStage::Internal, 1),
            invariant: "Arena index corrupted".to_string(),
            location: "arena.rs:42".to_string(),
            backtrace: None,
        }));
        
        assert!(error.is_internal());
        assert_eq!(error.code(), "SHA-I001");
    }

    #[test]
    fn test_recoverable_error() {
        let error = CompilerError::RecoverableError(RecoverableError {
            code: ShaErrorCode::new(ErrorStage::Parser, 2),
            message: "Syntax error".to_string(),
            span: None,
            can_continue: true,
        });
        
        assert!(error.is_recoverable());
    }
}
