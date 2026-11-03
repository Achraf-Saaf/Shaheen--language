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
    /// `AO-E30003-DIAGNOSTIC-CONTRACT-01`: a discovered function has no registered
    /// ownership signature (compiler-internal registration gap) -> E30010.
    OwnershipSignatureMissing,
    /// `AO-E30003-DIAGNOSTIC-CONTRACT-01`: the called name resolves to no function at
    /// all -> E20014. Never used for a name the analyzer already knows.
    UnknownFunction,
    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: the name is declared in the standard
    /// library prelude but this build registers no ownership signature and no
    /// runtime backing for it -> E20024. It is neither `UnknownFunction` (the
    /// declaration exists) nor `OwnershipSignatureMissing` (nothing is
    /// mis-registered; the feature is absent).
    UnsupportedStdlibOperation,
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
