// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Core Infrastructure
// ═══════════════════════════════════════════════════════════════════════

#[cfg(test)]
use crate::ast::Position;
use crate::ast::Span;
use std::fmt;

// ═══════════════════════════════════════════════════════════════════════
// Error Severity
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Help,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Help => "help",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Category
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticCategory {
    Parser,
    Semantic,
    Ownership,
    Borrow,
    Lifetime,
    Type,
    MIR,
    SSA,
    Optimization,
    Backend,
    Lint,
    Compiler,
}

impl DiagnosticCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagnosticCategory::Parser => "parser",
            DiagnosticCategory::Semantic => "semantic",
            DiagnosticCategory::Ownership => "ownership",
            DiagnosticCategory::Borrow => "borrow",
            DiagnosticCategory::Lifetime => "lifetime",
            DiagnosticCategory::Type => "type",
            DiagnosticCategory::MIR => "mir",
            DiagnosticCategory::SSA => "ssa",
            DiagnosticCategory::Optimization => "optimization",
            DiagnosticCategory::Backend => "backend",
            DiagnosticCategory::Lint => "lint",
            DiagnosticCategory::Compiler => "compiler",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Error Code
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorCode {
    pub code: u16,
    pub category: DiagnosticCategory,
}

impl ErrorCode {
    pub const fn new(code: u16, category: DiagnosticCategory) -> Self {
        Self { code, category }
    }

    pub const fn parser(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Parser)
    }

    pub const fn semantic(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Semantic)
    }

    pub const fn ownership(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Ownership)
    }

    pub const fn borrow(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Borrow)
    }

    pub const fn type_error(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Type)
    }

    pub const fn mir(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::MIR)
    }

    pub const fn backend(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Backend)
    }

    pub const fn lint(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Lint)
    }

    pub const fn compiler(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Compiler)
    }

    pub fn as_str(self) -> String {
        let prefix = match self.category {
            DiagnosticCategory::Parser => "E1",
            DiagnosticCategory::Semantic => "E2",
            DiagnosticCategory::Ownership => "E3",
            DiagnosticCategory::Borrow => "E3",
            DiagnosticCategory::Lifetime => "E3",
            DiagnosticCategory::Type => "E2",
            DiagnosticCategory::MIR => "E4",
            DiagnosticCategory::SSA => "E4",
            DiagnosticCategory::Optimization => "E4",
            DiagnosticCategory::Backend => "E5",
            DiagnosticCategory::Lint => "W1",
            DiagnosticCategory::Compiler => "C1",
        };
        format!("{}{:04}", prefix, self.code)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Label - Secondary spans with messages
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
    pub style: LabelStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelStyle {
    Primary,
    Secondary,
    Suggestion,
}

impl Label {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Secondary,
        }
    }

    pub fn primary(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Primary,
        }
    }

    pub fn suggestion(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Suggestion,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Suggestion - Code fixes
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub span: Option<Span>,
    pub message: String,
    pub suggestion_code: String,
    pub applicability: Applicability,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applicability {
    MachineApplicable,
    HasPlaceholders,
    MaybeIncorrect,
    Unspecified,
}

impl Suggestion {
    pub fn new(message: impl Into<String>, suggestion_code: impl Into<String>) -> Self {
        Self {
            span: None,
            message: message.into(),
            suggestion_code: suggestion_code.into(),
            applicability: Applicability::Unspecified,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_applicability(mut self, applicability: Applicability) -> Self {
        self.applicability = applicability;
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic - The core diagnostic structure
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: ErrorCode,
    pub severity: Severity,
    pub message: String,
    pub primary_span: Option<Span>,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub suggestions: Vec<Suggestion>,
    pub category: DiagnosticCategory,
    pub file_id: Option<usize>,
}

impl Diagnostic {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn warning(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn note(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Note,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn with_primary_span(mut self, span: Span) -> Self {
        self.primary_span = Some(span);
        self
    }

    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.suggestions.push(suggestion);
        self
    }

    pub fn with_file_id(mut self, file_id: usize) -> Self {
        self.file_id = Some(file_id);
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// DiagnosticBuilder - Fluent API for building diagnostics
// ═══════════════════════════════════════════════════════════════════════

pub struct DiagnosticBuilder {
    diagnostic: Diagnostic,
}

impl DiagnosticBuilder {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::new(code, message),
        }
    }

    pub fn warning(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::warning(code, message),
        }
    }

    pub fn note(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::note(code, message),
        }
    }

    pub fn primary_span(mut self, span: Span) -> Self {
        self.diagnostic.primary_span = Some(span);
        self
    }

    pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic.labels.push(Label::new(span, message));
        self
    }

    pub fn primary_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic.labels.push(Label::primary(span, message));
        self
    }

    pub fn suggestion_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic
            .labels
            .push(Label::suggestion(span, message));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.diagnostic.notes.push(note.into());
        self
    }

    pub fn suggestion(
        mut self,
        message: impl Into<String>,
        suggestion_code: impl Into<String>,
    ) -> Self {
        self.diagnostic
            .suggestions
            .push(Suggestion::new(message, suggestion_code));
        self
    }

    pub fn suggestion_with_span(
        mut self,
        span: Span,
        message: impl Into<String>,
        suggestion_code: impl Into<String>,
    ) -> Self {
        self.diagnostic
            .suggestions
            .push(Suggestion::new(message, suggestion_code).with_span(span));
        self
    }

    pub fn file_id(mut self, file_id: usize) -> Self {
        self.diagnostic.file_id = Some(file_id);
        self
    }

    pub fn build(self) -> Diagnostic {
        self.diagnostic
    }
}

impl From<DiagnosticBuilder> for Diagnostic {
    fn from(builder: DiagnosticBuilder) -> Self {
        builder.build()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Predefined Error Codes (will be expanded)
// ═══════════════════════════════════════════════════════════════════════

pub mod error_codes {
    use super::ErrorCode;

    // Parser errors (E1000-E1999)
    pub const PARSE_UNEXPECTED_TOKEN: ErrorCode = ErrorCode::parser(1);
    pub const PARSE_INVALID_SYNTAX: ErrorCode = ErrorCode::parser(2);
    pub const PARSE_UNEXPECTED_EOF: ErrorCode = ErrorCode::parser(3);
    pub const PARSE_INVALID_ESCAPE: ErrorCode = ErrorCode::parser(4);
    pub const PARSE_INVALID_NUMBER: ErrorCode = ErrorCode::parser(5);

    // Semantic errors (E2000-E2999)
    pub const SEM_UNDEFINED_VARIABLE: ErrorCode = ErrorCode::semantic(1);
    pub const SEM_ALREADY_DEFINED: ErrorCode = ErrorCode::semantic(2);
    pub const SEM_TYPE_MISMATCH: ErrorCode = ErrorCode::semantic(3);
    pub const SEM_INVALID_OPERATION: ErrorCode = ErrorCode::semantic(4);
    pub const SEM_INVALID_ARGUMENT: ErrorCode = ErrorCode::semantic(5);
    pub const SEM_RETURN_OUTSIDE_FUNCTION: ErrorCode = ErrorCode::semantic(6);
    pub const SEM_INVALID_BREAK: ErrorCode = ErrorCode::semantic(7);
    pub const SEM_INVALID_CONTINUE: ErrorCode = ErrorCode::semantic(8);
    pub const SEM_MISSING_RETURN_VALUE: ErrorCode = ErrorCode::semantic(9);
    pub const SEM_INVALID_FUNCTION_CALL: ErrorCode = ErrorCode::semantic(10);
    pub const SEM_INVALID_SWITCH: ErrorCode = ErrorCode::semantic(11);
    pub const SEM_DUPLICATE_CASE: ErrorCode = ErrorCode::semantic(12);
    pub const SEM_DUPLICATE_IMPL: ErrorCode = ErrorCode::semantic(13);
    /// `AO-E30003-DIAGNOSTIC-CONTRACT-01`: a called function is not defined anywhere
    /// (name resolution). `semantic(9)` -- which would render `E20009` -- is already
    /// `SEM_MISSING_RETURN_VALUE`, and the comment above records `semantic 1-13` as
    /// used, so this is the first free semantic number.
    ///
    /// Meaning: the CALLER named a function that the analyzer does not know. It must
    /// only be emitted when the name is unknown to `discovered_functions` and
    /// `function_return_types`; a known name with a missing ownership signature is a
    /// registration gap (`OWN_MISSING_SIGNATURE`), never this code.
    pub const SEM_UNKNOWN_FUNCTION: ErrorCode = ErrorCode::semantic(14);

    // A3 [M-3]: unresolved generic-type inference. Renders E20018.
    // semantic(18) is the first number unused in the E2xxxx render space
    // (used: semantic 1-13,20-23; type_error 1-17,100-164). It is a
    // SEMANTIC-category code, distinct from the colliding E20001
    // (SEM_UNDEFINED_VARIABLE == trait TRAIT_NOT_IMPLEMENTED error). A valid
    // program must never reach MIR monomorphization on this path: the code is
    // emitted at the semantic layer (coded channel, Arabic message) as the
    // last barrier BEFORE ArenaToMir, then STOP — no MIR specialization, no
    // ICE, no Unknown back door.
    pub const SEM_GENERIC_INFERENCE: ErrorCode = ErrorCode::semantic(18);

    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: a stdlib declaration this build does
    /// not implement. The prelude declares 128 `خارجي` functions; 37 are
    /// registered in `builtin_registry` (ownership signature + lowering +
    /// runtime definition), 91 are not. Calling one of those 91 is not a
    /// compiler registration gap (`OWN_MISSING_SIGNATURE`) and not a name that
    /// does not exist (`SEM_UNKNOWN_FUNCTION`) -- the declaration is real and
    /// visible, only the implementation is missing. Renders E20024, the first
    /// semantic number unused in the E2xxxx render space (used: semantic
    /// 1-14,18,20-23; type_error 1-17,100-164).
    pub const SEM_UNSUPPORTED_STDLIB: ErrorCode = ErrorCode::semantic(24);

    /// Async functions and await are parsed but not yet lowered with sound
    /// suspension, ownership, and drop semantics. Reject them in every pipeline.
    pub const SEM_UNSUPPORTED_ASYNC: ErrorCode = ErrorCode::semantic(25);

    // Object safety errors (E2000-E2999)
    pub const OBJECT_SAFETY_GENERIC_METHOD: ErrorCode = ErrorCode::semantic(20);
    pub const OBJECT_SAFETY_SELF_BY_VALUE: ErrorCode = ErrorCode::semantic(21);
    pub const OBJECT_SAFETY_SELF_RETURN: ErrorCode = ErrorCode::semantic(22);
    pub const OBJECT_SAFETY_ASSOCIATED_TYPE: ErrorCode = ErrorCode::semantic(23);

    // Ownership errors (E3000-E3999)
    pub const OWN_CANNOT_MOVE: ErrorCode = ErrorCode::ownership(1);
    pub const OWN_CANNOT_BORROW: ErrorCode = ErrorCode::ownership(2);
    pub const OWN_USE_AFTER_MOVE: ErrorCode = ErrorCode::ownership(3);
    pub const OWN_CANNOT_DEREFERENCE: ErrorCode = ErrorCode::ownership(4);
    pub const OWN_INVALID_TYPE_CAST: ErrorCode = ErrorCode::ownership(5);
    pub const OWN_OPTIONAL_UNWRAP_REQUIRED: ErrorCode = ErrorCode::ownership(6);
    pub const OWN_INVALID_INDEX: ErrorCode = ErrorCode::ownership(7);
    pub const OWN_INDEX_OUT_OF_BOUNDS: ErrorCode = ErrorCode::ownership(8);
    pub const OWN_DIVISION_BY_ZERO: ErrorCode = ErrorCode::ownership(9);
    /// `AO-E30003-DIAGNOSTIC-CONTRACT-01`: a *discovered* function has no registered
    /// ownership signature. This is a compiler-internal registration gap and is a
    /// whole-program property, so it is reported once by
    /// `SemanticAnalyzer::validate_ownership_signatures` -- not per call site.
    ///
    /// It exists because the ownership table had no code for this case, so the gap was
    /// rendered as `OWN_USE_AFTER_MOVE` (E30003). With this constant, E30003 means what
    /// it documents ("use after move") again.
    pub const OWN_MISSING_SIGNATURE: ErrorCode = ErrorCode::ownership(10);
    /// A declared extern signature disagrees with the runtime ABI it names.
    ///
    /// The runtime registry (`runtime_abi::create_default_registry`) is the
    /// authority for the C boundary; a declaration that retypes a runtime
    /// symbol (e.g. a pointer-returning allocator declared `-> عدد`) would
    /// otherwise silently reinterpret raw pointer bits as integers.
    pub const OWN_FFI_ABI_MISMATCH: ErrorCode = ErrorCode::ownership(11);
    /// P0-a: the left operand of a store is not a place whose storage identity
    /// the compiler can prove. Indexed targets and field paths that cross an
    /// index are lowered today into a temporary read of the target, so the
    /// store is silently lost; such shapes are rejected until the runtime-
    /// mediated element-lvalue path (P0-b) lands.
    pub const OWN_UNSUPPORTED_ASSIGNMENT_TARGET: ErrorCode = ErrorCode::ownership(12);
    /// `AO-DIAG-CODE-OWNERSHIP-01` (B28-D): a reference to a function-local
    /// value escapes through `return`. This is an ownership condition, not a
    /// malformed MIR block; before this number it was rendered as
    /// `MIR_INVALID_BLOCK` (`E40001`), which also carried structural MIR
    /// errors and made one code mean unrelated things.
    pub const OWN_DANGLING_REFERENCE: ErrorCode = ErrorCode::ownership(13);

    // MIR errors (E4000-E4999)
    pub const MIR_INVALID_BLOCK: ErrorCode = ErrorCode::mir(1);
    pub const MIR_INVALID_TERMINATOR: ErrorCode = ErrorCode::mir(2);
    pub const MIR_INVALID_PLACE: ErrorCode = ErrorCode::mir(3);
    pub const MIR_INVALID_RVALUE: ErrorCode = ErrorCode::mir(4);
    /// P0-a defense in depth: a store target the backend cannot address reached
    /// lowering. The front end rejects these shapes; reaching codegen with one
    /// is a compiler invariant violation and must never compile.
    pub const MIR_UNSUPPORTED_ASSIGNMENT_TARGET: ErrorCode = ErrorCode::mir(5);
    /// A function or method declares a non-Void return type but has a
    /// reachable path to the end of its body. Lowering must not fabricate a
    /// value; the default path reports the missing return here (the arena path
    /// reports it during its own body analysis).
    pub const MIR_MISSING_RETURN: ErrorCode = ErrorCode::mir(6);
    /// A method call reached lowering with no registered signature for its
    /// computed callee name. The call has no resolvable return type or target
    /// ABI; guessing one (previously `عدد`) produced a call to an undefined
    /// symbol with a fabricated type.
    pub const MIR_UNRESOLVED_METHOD_RETURN: ErrorCode = ErrorCode::mir(7);
    /// A value-returning body ends in a trailing expression whose value the
    /// compiler cannot hand to the caller: the operand names a local this
    /// block's own scope-exit sweep still destroys, and the transfer authority
    /// recorded no move fact for it. Returning it would give the caller a handle
    /// to memory the callee releases (a double release behind a `Copy`), so the
    /// tail is not taken and the program is rejected instead of silently
    /// mis-compiled.
    pub const MIR_TAIL_RETURN_NOT_TRANSFERRED: ErrorCode = ErrorCode::mir(8);
    /// `AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01` (D-8): an explicit `&place`
    /// whose target is neither a whole local nor a struct field on a local.
    /// Served legacy MIR has no index projection, so no place can be named for
    /// `&م[i]`. Before this code, a binding initialised from such a borrow was
    /// left uninitialised (the variable's slot was read through a null pointer
    /// at run time) and a borrow in expression position silently became the
    /// integer 0 -- both compiled without a diagnostic. This barrier is fatal:
    /// `--force` must not turn a missing place into an artifact.
    pub const MIR_UNSUPPORTED_BORROW_PLACE: ErrorCode = ErrorCode::mir(9);
    /// `AO-LEGACY-OPTION-INSTANCE-UNRESOLVED-01`: a builtin `خيار<T>` /
    /// `نتيجه<T, E>` value reached lowering without a concrete instance.
    ///
    /// The canonical layout is `{ payload…, i1 tag }`; its width and field
    /// types come from the instance, so a value whose payload type cannot be
    /// named has no honest representation. Guessing one (the old `{ i64, i64 }`
    /// fallback or a bare `enum_<base>`) writes a layout the binding was not
    /// declared with — an ABI-level miscompile, not a cosmetic gap. Fatal:
    /// `--force` must not turn an unknown layout into an artifact.
    pub const MIR_UNSUPPORTED_OPTION_INSTANCE: ErrorCode = ErrorCode::mir(10);
    /// `AO-LEGACY-IFLET-PATTERN-UNSUPPORTED-01`: `اذا دع <pattern> = …` whose
    /// pattern is not a plain binding. Served legacy MIR binds exactly one
    /// payload slot, so a destructuring pattern cannot be honoured; before this
    /// code the pattern was ignored and the body ran with the whole aggregate
    /// bound to the name (or with no binding at all).
    pub const MIR_UNSUPPORTED_IF_LET_PATTERN: ErrorCode = ErrorCode::mir(11);
    /// `AO-DIAG-CODE-OWNERSHIP-01` (B28-D): the runtime array-append result
    /// aliases its target, so using that result as a later append destination
    /// is rejected. The condition used to be reported under the structural
    /// `MIR_INVALID_BLOCK` (`E40001`) in both pipelines.
    pub const MIR_ARRAY_PUSH_ALIAS: ErrorCode = ErrorCode::mir(12);

    // Backend errors (E5000-E5999)
    pub const BACKEND_LLVM_ERROR: ErrorCode = ErrorCode::backend(1);
    pub const BACKEND_CODEGEN_ERROR: ErrorCode = ErrorCode::backend(2);
    pub const BACKEND_LINK_ERROR: ErrorCode = ErrorCode::backend(3);

    // Lint warnings (W1000-W1999)
    pub const LINT_UNUSED_VARIABLE: ErrorCode = ErrorCode::lint(1);
    pub const LINT_UNUSED_FUNCTION: ErrorCode = ErrorCode::lint(2);
    pub const LINT_DEAD_CODE: ErrorCode = ErrorCode::lint(3);
    pub const LINT_UNUSED_BORROW: ErrorCode = ErrorCode::lint(4);

    // Compiler internal errors (C1000-C1999)
    pub const COMPILER_MISSING_SIGNATURE: ErrorCode = ErrorCode::compiler(1);

    // Type errors (E2000-E2999, type_error category)
    // Trait diagnostics
    pub const TRAIT_NOT_IMPLEMENTED: ErrorCode = ErrorCode::type_error(1);
    pub const TRAIT_MISSING_BOUND: ErrorCode = ErrorCode::type_error(2);
    pub const TRAIT_MISSING_METHOD: ErrorCode = ErrorCode::type_error(3);
    pub const TRAIT_SUPER_NOT_IMPLEMENTED: ErrorCode = ErrorCode::type_error(4);
    pub const TRAIT_DUPLICATE_IMPL: ErrorCode = ErrorCode::type_error(5);
    pub const TRAIT_OVERLAPPING_IMPL: ErrorCode = ErrorCode::type_error(6);
    pub const TRAIT_ASSOC_TYPE_MISSING: ErrorCode = ErrorCode::type_error(7);
    pub const TRAIT_ASSOC_TYPE_MISMATCH: ErrorCode = ErrorCode::type_error(8);
    pub const TRAIT_METHOD_RESOLUTION_FAILED: ErrorCode = ErrorCode::type_error(9);
    pub const TRAIT_UNRESOLVED_CALL: ErrorCode = ErrorCode::type_error(10);
    pub const TRAIT_COHERENCE_VIOLATION: ErrorCode = ErrorCode::type_error(11);
    pub const TRAIT_AMBIGUOUS_CALL: ErrorCode = ErrorCode::type_error(12);
    // Const diagnostics (E20013-E20017)
    pub const CONST_NOT_CONST_EXPR: ErrorCode = ErrorCode::type_error(13);
    pub const CONST_OVERFLOW: ErrorCode = ErrorCode::type_error(14);
    pub const CONST_DIVISION_BY_ZERO: ErrorCode = ErrorCode::type_error(15);
    pub const CONST_UNKNOWN_NAME: ErrorCode = ErrorCode::type_error(16);
    pub const CONST_INVALID_OPERATION: ErrorCode = ErrorCode::type_error(17);

    pub const ALL: &[ErrorCode] = &[
        PARSE_UNEXPECTED_TOKEN,
        PARSE_INVALID_SYNTAX,
        PARSE_UNEXPECTED_EOF,
        PARSE_INVALID_ESCAPE,
        PARSE_INVALID_NUMBER,
        SEM_UNDEFINED_VARIABLE,
        SEM_ALREADY_DEFINED,
        SEM_TYPE_MISMATCH,
        SEM_INVALID_OPERATION,
        SEM_INVALID_ARGUMENT,
        SEM_RETURN_OUTSIDE_FUNCTION,
        SEM_INVALID_BREAK,
        SEM_INVALID_CONTINUE,
        SEM_MISSING_RETURN_VALUE,
        SEM_INVALID_FUNCTION_CALL,
        SEM_INVALID_SWITCH,
        SEM_DUPLICATE_CASE,
        SEM_DUPLICATE_IMPL,
        SEM_UNKNOWN_FUNCTION,
        SEM_GENERIC_INFERENCE,
        SEM_UNSUPPORTED_STDLIB,
        SEM_UNSUPPORTED_ASYNC,
        OBJECT_SAFETY_GENERIC_METHOD,
        OBJECT_SAFETY_SELF_BY_VALUE,
        OBJECT_SAFETY_SELF_RETURN,
        OBJECT_SAFETY_ASSOCIATED_TYPE,
        OWN_CANNOT_MOVE,
        OWN_CANNOT_BORROW,
        OWN_USE_AFTER_MOVE,
        OWN_CANNOT_DEREFERENCE,
        OWN_INVALID_TYPE_CAST,
        OWN_OPTIONAL_UNWRAP_REQUIRED,
        OWN_INVALID_INDEX,
        OWN_INDEX_OUT_OF_BOUNDS,
        OWN_DIVISION_BY_ZERO,
        OWN_MISSING_SIGNATURE,
        OWN_FFI_ABI_MISMATCH,
        OWN_UNSUPPORTED_ASSIGNMENT_TARGET,
        OWN_DANGLING_REFERENCE,
        MIR_INVALID_BLOCK,
        MIR_INVALID_TERMINATOR,
        MIR_INVALID_PLACE,
        MIR_INVALID_RVALUE,
        MIR_UNSUPPORTED_ASSIGNMENT_TARGET,
        MIR_MISSING_RETURN,
        MIR_UNRESOLVED_METHOD_RETURN,
        MIR_TAIL_RETURN_NOT_TRANSFERRED,
        MIR_UNSUPPORTED_BORROW_PLACE,
        MIR_UNSUPPORTED_OPTION_INSTANCE,
        MIR_UNSUPPORTED_IF_LET_PATTERN,
        MIR_ARRAY_PUSH_ALIAS,
        BACKEND_LLVM_ERROR,
        BACKEND_CODEGEN_ERROR,
        BACKEND_LINK_ERROR,
        LINT_UNUSED_VARIABLE,
        LINT_UNUSED_FUNCTION,
        LINT_DEAD_CODE,
        LINT_UNUSED_BORROW,
        COMPILER_MISSING_SIGNATURE,
        TRAIT_NOT_IMPLEMENTED,
        TRAIT_MISSING_BOUND,
        TRAIT_MISSING_METHOD,
        TRAIT_SUPER_NOT_IMPLEMENTED,
        TRAIT_DUPLICATE_IMPL,
        TRAIT_OVERLAPPING_IMPL,
        TRAIT_ASSOC_TYPE_MISSING,
        TRAIT_ASSOC_TYPE_MISMATCH,
        TRAIT_METHOD_RESOLUTION_FAILED,
        TRAIT_UNRESOLVED_CALL,
        TRAIT_COHERENCE_VIOLATION,
        TRAIT_AMBIGUOUS_CALL,
        CONST_NOT_CONST_EXPR,
        CONST_OVERFLOW,
        CONST_DIVISION_BY_ZERO,
        CONST_UNKNOWN_NAME,
        CONST_INVALID_OPERATION,
    ];

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_code_formatting() {
        let code = error_codes::SEM_UNDEFINED_VARIABLE;
        assert_eq!(code.as_str(), "E20001");
    }

    #[test]
    fn test_diagnostic_builder() {
        let span = Span {
            start: Position { line: 1, column: 5 },
            end: Position {
                line: 1,
                column: 10,
            },
        };

        let diagnostic =
            DiagnosticBuilder::new(error_codes::SEM_UNDEFINED_VARIABLE, "variable not found")
                .primary_span(span.clone())
                .with_note("variables must be declared before use")
                .suggestion("declare the variable", "let x = 42;")
                .build();

        assert_eq!(diagnostic.code, error_codes::SEM_UNDEFINED_VARIABLE);
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.message, "variable not found");
        assert_eq!(diagnostic.primary_span, Some(span));
        assert_eq!(diagnostic.notes.len(), 1);
        assert_eq!(diagnostic.suggestions.len(), 1);
    }

    #[test]
    fn test_warning_diagnostic() {
        let diagnostic = Diagnostic::warning(error_codes::LINT_UNUSED_VARIABLE, "unused variable");
        assert_eq!(diagnostic.severity, Severity::Warning);
    }

    #[test]
    fn test_label_styles() {
        let span = Span {
            start: Position { line: 1, column: 1 },
            end: Position { line: 1, column: 5 },
        };

        let primary = Label::primary(span.clone(), "primary");
        assert_eq!(primary.style, LabelStyle::Primary);

        let secondary = Label::new(span.clone(), "secondary");
        assert_eq!(secondary.style, LabelStyle::Secondary);

        let suggestion = Label::suggestion(span, "suggestion");
        assert_eq!(suggestion.style, LabelStyle::Suggestion);
    }
}
