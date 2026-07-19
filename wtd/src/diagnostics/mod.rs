// T2.1: Diagnostics Module
// Compiler Diagnostics Framework - ICE, Error Reporting, Bug Reports

pub mod codes;
pub mod ice;
pub mod diagnostic;
pub mod error_builder;
pub mod formatter;
pub mod report;
pub mod panic_classifier;
pub mod ice_example;
pub mod ice_registry;
pub mod compiler_error;

// Re-export commonly used types
pub use codes::IceCode;
pub use ice::{Ice, IceSpan, CompilerStage, CompilerPipeline};
pub use diagnostic::{Diagnostic, DiagnosticLevel, DiagnosticSpan, SpanHighlight, RelatedDiagnostic};
pub use error_builder::{DiagnosticBuilder, IceBuilder};
pub use formatter::{DiagnosticFormatter, JsonFormatter};
pub use report::{BugReportPackage, CrashReportManager};
pub use panic_classifier::{PanicClassifier, PanicCategory, PanicAction, ClassifiedPanic};
pub use ice_registry::{IceRegistry, IceEntry, IceSeverity, IceCategory, IceStatus, IceStatistics};
pub use compiler_error::{
    CompilerError, CompilerResult, ShaErrorCode, ErrorStage,
    UserError, InternalCompilerError, RecoverableError, FatalError,
    LexError, ParseError, SemanticError, TypeError,
    ArenaInvariant, MIRInvariant, BackendInvariant, OptimizerInvariant,
    SourceSpan
};
