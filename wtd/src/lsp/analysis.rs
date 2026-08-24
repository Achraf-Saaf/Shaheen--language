use crate::source_manager::FileId;

// ═══════════════════════════════════════════════════════════════════════
// DX-2.0 — Tooling diagnostic contract.
//
// This is the STABLE contract between the compiler and any tooling consumer
// (LSP, CLI, future IDE). It deliberately carries ONLY tooling-level facts:
//
//   ToolingDiagnostic {
//       severity,
//       message,          // Arabic, human-readable
//       range,            // logical UTF-16 (0-based line/character)
//       code,             // stable, text-independent identifier (E-UNKNOWN-NAME …)
//       source,           // file / URI this diagnostic belongs to
//       related_information?,  // secondary spans (notes, labels)
//   }
//
// It MUST NOT leak compiler internals: Arena AST, SemanticArena, ownership
// internals, parser implementation. Tooling (especially LSP) must never have
// to parse the Arabic message to decide what kind of error this is — it keys
// off `code`.
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolingSeverity {
    Error,
    Warning,
    Note,
    Help,
}

/// A logical source range.
///
/// Positions are **0-based** and in **UTF-16 code units** (the LSP convention).
/// This is the ONLY unit tooling ever sees; byte/char→UTF-16 conversion
/// happens once, at the compiler boundary (`unicode.rs`), never in the adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolingRange {
    /// 0-based line
    pub start_line: u32,
    /// 0-based UTF-16 character
    pub start_character: u32,
    /// 0-based line
    pub end_line: u32,
    /// 0-based UTF-16 character
    pub end_character: u32,
}

impl ToolingRange {
    pub fn new(
        start_line: u32,
        start_character: u32,
        end_line: u32,
        end_character: u32,
    ) -> Self {
        Self {
            start_line,
            start_character,
            end_line,
            end_character,
        }
    }
}

/// Secondary information attached to a diagnostic (like rustc's `= note:`).
#[derive(Debug, Clone)]
pub struct ToolingRelatedInfo {
    pub message: String,
    pub range: ToolingRange,
}

#[derive(Debug, Clone)]
pub struct ToolingDiagnostic {
    pub severity: ToolingSeverity,
    /// Arabic, human-readable message (safe to show verbatim in the IDE).
    pub message: String,
    /// Logical UTF-16 range (0-based). Never a dummy range in DX-2.
    pub range: ToolingRange,
    /// Stable identifier independent of the message text, e.g. "E-UNKNOWN-NAME".
    /// The LSP/IDE keys off this; never off the Arabic message.
    pub code: Option<String>,
    /// File / URI this diagnostic belongs to.
    pub source: Option<String>,
    pub related_information: Vec<ToolingRelatedInfo>,
}

impl ToolingDiagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            severity: ToolingSeverity::Error,
            message: message.into(),
            range: ToolingRange::new(0, 0, 0, 0),
            code: None,
            source: None,
            related_information: Vec::new(),
        }
    }

    pub fn with_range(mut self, range: ToolingRange) -> Self {
        self.range = range;
        self
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }
}

/// A stable contract for tooling (LSP, CLI, Future IDE).
pub struct AnalysisResult {
    /// The ID of the analyzed file
    pub file_id: FileId,
    /// Source code text for this analysis
    pub source: String,
    /// Compiler diagnostics converted into tooling-level diagnostics.
    /// Empty when the source is valid — callers must publish an empty list
    /// so the editor clears previously shown (stale) diagnostics.
    pub diagnostics: Vec<ToolingDiagnostic>,
}

impl AnalysisResult {
    pub fn new(file_id: FileId, source: String, diagnostics: Vec<ToolingDiagnostic>) -> Self {
        Self {
            file_id,
            diagnostics,
            source,
        }
    }
}
