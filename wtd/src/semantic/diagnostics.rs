//! Semantic Diagnostics
//!
//! Error types and diagnostic helpers for the semantic analyzer.

use crate::ast::Span;

/// خطأ دلالي مع معلومات الموقع
#[derive(Debug, Clone)]
pub struct SemanticError {
    pub message: String,
    pub span: Option<Span>,
    pub error_type: SemanticErrorType,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SemanticErrorType {
    UndefinedVariable,
    AlreadyDefined,
    TypeMismatch,
    InvalidOperation,
    InvalidArgument,
    ReturnOutsideFunction,
    InvalidBreak,
    InvalidContinue,
    OwnershipError,
    DuplicateImpl,
    CannotDereference,
    InvalidTypeCast,
    OptionalUnwrapRequired,
    InvalidIndex,
    IndexOutOfBounds,
    DivisionByZero,
    InvalidFunctionCall,
    MissingReturnValue,
    InvalidSwitch,
    DuplicateCase,
    Other(String),
}

impl std::fmt::Display for SemanticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(span) = &self.span {
            write!(f, "[{}] {}", span, self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}

impl std::error::Error for SemanticError {}
