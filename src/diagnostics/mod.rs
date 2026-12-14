// T2.1: Diagnostics Module
// Compiler Diagnostics Framework - ICE, Error Reporting, Bug Reports

pub mod codes;
pub mod diagnostic;
pub mod error_builder;
pub mod formatter;
pub mod ice;
pub mod ice_example;
pub mod panic_classifier;
pub mod report;
// Re-export commonly used types
pub use codes::IceCode;
pub use diagnostic::{
    Diagnostic, DiagnosticLevel, DiagnosticSpan, RelatedDiagnostic, SpanHighlight,
};
pub use error_builder::{DiagnosticBuilder, IceBuilder};
pub use formatter::{DiagnosticFormatter, JsonFormatter};
pub use ice::{CompilerPipeline, CompilerStage, Ice, IceSpan};
pub use panic_classifier::{ClassifiedPanic, PanicAction, PanicCategory, PanicClassifier};
pub use report::{BugReportPackage, CrashReportManager};
