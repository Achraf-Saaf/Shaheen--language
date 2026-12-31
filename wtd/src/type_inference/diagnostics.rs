// ═══════════════════════════════════════════════════════════════════════
// C3.5 — Semantic Diagnostics Contract for Type Inference.
//
// This module defines the diagnostic model that bridges TypeError
// (solver-level) to the core Diagnostic engine and LSP ToolingDiagnostic.
//
// Design rules:
//   - TypeDiagnosticCode is STABLE — never renumber, append only
//   - Semantic classification is what matters, not string comparison
//   - Unknown ≠ Unsupported ≠ Missing implementation ≠ Internal error
//   - Every diagnostic carries origin info for traceability
//   - Conversion to Diagnostic (core) and ToolingDiagnostic (LSP) is lossless
// ═══════════════════════════════════════════════════════════════════════

use crate::ast::Span;
use crate::diagnostic::{
    Diagnostic, ErrorCode, Label, LabelStyle, Severity,
};
use crate::lsp::analysis::{ToolingDiagnostic, ToolingRange, ToolingRelatedInfo, ToolingSeverity};
use crate::type_inference::error::{ConstraintOrigin, TypeError, TypeTerm};
use std::fmt;

// ── Stable Diagnostic Codes ────────────────────────────────────────────

/// Stable diagnostic codes for type inference errors.
///
/// These are semantic classifications. Two diagnostics with the same code
/// are semantically equivalent, even if their Arabic messages differ.
/// DO NOT renumber — append new codes at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TypeDiagnosticCode {
    // G1 — Type mismatch
    TypeMismatch = 1,

    // G2 — Trait diagnostics
    TraitNotImplemented = 10,
    TraitMethodMissing = 11,
    SuperTraitMissing = 12,

    // G3 — Associated type diagnostics
    AssociatedTypeMissing = 20,
    AssociatedTypeMismatch = 21,
    AssociatedTypeNotResolved = 22,

    // G4 — Method resolution
    MethodNotFound = 30,
    MultipleApplicableMethods = 31,
    TraitMethodExistsButBoundUnsatisfied = 32,
    MethodFoundViaSuperTrait = 33,

    // G5 — Generic diagnostics
    GenericArityMismatch = 40,
    GenericBoundNotSatisfied = 41,
    CannotInferGeneric = 42,

    // G6 — Unknown contract enforcement
    UnknownIsGenuinelyUnresolved = 50,

    // Solver-level
    UnsolvedTypeVar = 60,
    OccursCheck = 61,
    CyclicTypeVar = 62,
    InferenceFailed = 63,
    CannotInferExpression = 64,
}

impl TypeDiagnosticCode {
    /// Stable string code for LSP/tooling (e.g., "E-TYPE-001").
    pub fn as_tooling_code(self) -> &'static str {
        match self {
            Self::TypeMismatch => "E-TYPE-001",

            Self::TraitNotImplemented => "E-TRAIT-010",
            Self::TraitMethodMissing => "E-TRAIT-011",
            Self::SuperTraitMissing => "E-TRAIT-012",

            Self::AssociatedTypeMissing => "E-TRAIT-020",
            Self::AssociatedTypeMismatch => "E-TRAIT-021",
            Self::AssociatedTypeNotResolved => "E-TRAIT-022",

            Self::MethodNotFound => "E-TRAIT-030",
            Self::MultipleApplicableMethods => "E-TRAIT-031",
            Self::TraitMethodExistsButBoundUnsatisfied => "E-TRAIT-032",
            Self::MethodFoundViaSuperTrait => "E-TRAIT-033",

            Self::GenericArityMismatch => "E-GEN-040",
            Self::GenericBoundNotSatisfied => "E-GEN-041",
            Self::CannotInferGeneric => "E-GEN-042",

            Self::UnknownIsGenuinelyUnresolved => "E-TYPE-050",

            Self::UnsolvedTypeVar => "E-TYPE-060",
            Self::OccursCheck => "E-TYPE-061",
            Self::CyclicTypeVar => "E-TYPE-062",
            Self::InferenceFailed => "E-TYPE-063",
            Self::CannotInferExpression => "E-TYPE-064",
        }
    }

    /// Maps to a core engine ErrorCode.
    pub fn as_error_code(self) -> ErrorCode {
        match self {
            Self::TypeMismatch => ErrorCode::type_error(100),
            Self::TraitNotImplemented => ErrorCode::type_error(110),
            Self::TraitMethodMissing => ErrorCode::type_error(111),
            Self::SuperTraitMissing => ErrorCode::type_error(112),
            Self::AssociatedTypeMissing => ErrorCode::type_error(120),
            Self::AssociatedTypeMismatch => ErrorCode::type_error(121),
            Self::AssociatedTypeNotResolved => ErrorCode::type_error(122),
            Self::MethodNotFound => ErrorCode::type_error(130),
            Self::MultipleApplicableMethods => ErrorCode::type_error(131),
            Self::TraitMethodExistsButBoundUnsatisfied => ErrorCode::type_error(132),
            Self::MethodFoundViaSuperTrait => ErrorCode::type_error(133),
            Self::GenericArityMismatch => ErrorCode::type_error(140),
            Self::GenericBoundNotSatisfied => ErrorCode::type_error(141),
            Self::CannotInferGeneric => ErrorCode::type_error(142),
            Self::UnknownIsGenuinelyUnresolved => ErrorCode::type_error(150),
            Self::UnsolvedTypeVar => ErrorCode::type_error(160),
            Self::OccursCheck => ErrorCode::type_error(161),
            Self::CyclicTypeVar => ErrorCode::type_error(162),
            Self::InferenceFailed => ErrorCode::type_error(163),
            Self::CannotInferExpression => ErrorCode::type_error(164),
        }
    }

    /// Severity for this code. All are errors except informational ones.
    pub fn severity(self) -> Severity {
        match self {
            Self::MethodFoundViaSuperTrait => Severity::Note,
            _ => Severity::Error,
        }
    }
}

// ── Semantic Classification ────────────────────────────────────────────

/// Semantic classification of a diagnostic — the category that must match
/// between old and new engines for G7 (diagnostic parity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SemanticClassification {
    TypeMismatch,
    TraitNotImplemented,
    TraitMethodMissing,
    SuperTraitMissing,
    AssociatedTypeMissing,
    AssociatedTypeMismatch,
    AssociatedTypeNotResolved,
    MethodNotFound,
    MultipleApplicableMethods,
    TraitMethodExistsButBoundUnsatisfied,
    GenericArityMismatch,
    GenericBoundNotSatisfied,
    CannotInferGeneric,
    UnknownGenuinelyUnresolved,
    UnsolvedTypeVar,
    OccursCheck,
    CyclicTypeVar,
    InferenceFailed,
}

impl TypeDiagnosticCode {
    /// Semantic classification — the abstract category for parity testing.
    pub fn classification(self) -> SemanticClassification {
        match self {
            Self::TypeMismatch => SemanticClassification::TypeMismatch,
            Self::TraitNotImplemented => SemanticClassification::TraitNotImplemented,
            Self::TraitMethodMissing => SemanticClassification::TraitMethodMissing,
            Self::SuperTraitMissing => SemanticClassification::SuperTraitMissing,
            Self::AssociatedTypeMissing => SemanticClassification::AssociatedTypeMissing,
            Self::AssociatedTypeMismatch => SemanticClassification::AssociatedTypeMismatch,
            Self::AssociatedTypeNotResolved => SemanticClassification::AssociatedTypeNotResolved,
            Self::MethodNotFound => SemanticClassification::MethodNotFound,
            Self::MultipleApplicableMethods => SemanticClassification::MultipleApplicableMethods,
            Self::TraitMethodExistsButBoundUnsatisfied => {
                SemanticClassification::TraitMethodExistsButBoundUnsatisfied
            }
            Self::GenericArityMismatch => SemanticClassification::GenericArityMismatch,
            Self::GenericBoundNotSatisfied => SemanticClassification::GenericBoundNotSatisfied,
            Self::CannotInferGeneric => SemanticClassification::CannotInferGeneric,
            Self::UnknownIsGenuinelyUnresolved => {
                SemanticClassification::UnknownGenuinelyUnresolved
            }
            Self::UnsolvedTypeVar => SemanticClassification::UnsolvedTypeVar,
            Self::OccursCheck => SemanticClassification::OccursCheck,
            Self::CyclicTypeVar => SemanticClassification::CyclicTypeVar,
            Self::InferenceFailed => SemanticClassification::InferenceFailed,
            _ => SemanticClassification::InferenceFailed,
        }
    }
}

// ── Related Span ───────────────────────────────────────────────────────

/// A secondary span attached to a diagnostic (note, label).
#[derive(Debug, Clone)]
pub struct RelatedSpan {
    pub span: Span,
    pub message: String,
    pub style: RelatedSpanStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatedSpanStyle {
    Primary,
    Secondary,
    Note,
    Help,
}

// ── TypeDiagnostic ─────────────────────────────────────────────────────

/// The semantic diagnostic produced by the type inference engine.
///
/// This is the canonical diagnostic type for C3.5. It carries:
///   - Stable code (TypeDiagnosticCode)
///   - Severity
///   - Arabic message
///   - Primary span (source location)
///   - Related spans (labels, notes)
///   - Notes array
///   - Origin info (ConstraintOrigin)
///
/// Convert to Diagnostic (core engine) via `to_diagnostic()`.
/// Convert to ToolingDiagnostic (LSP) via `to_tooling()`.
#[derive(Debug, Clone)]
pub struct TypeDiagnostic {
    pub code: TypeDiagnosticCode,
    pub severity: Severity,
    pub message: String,
    pub primary_span: Option<Span>,
    pub related: Vec<RelatedSpan>,
    pub notes: Vec<String>,
    pub origin: ConstraintOrigin,
}

impl TypeDiagnostic {
    pub fn new(code: TypeDiagnosticCode, message: String) -> Self {
        Self {
            severity: code.severity(),
            code,
            message,
            primary_span: None,
            related: Vec::new(),
            notes: Vec::new(),
            origin: ConstraintOrigin::Unknown,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.primary_span = Some(span);
        self
    }

    pub fn with_origin(mut self, origin: ConstraintOrigin) -> Self {
        self.origin = origin;
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_related(
        mut self,
        span: Span,
        message: impl Into<String>,
        style: RelatedSpanStyle,
    ) -> Self {
        self.related.push(RelatedSpan {
            span,
            message: message.into(),
            style,
        });
        self
    }

    pub fn with_expected_found(mut self, expected: &TypeTerm, found: &TypeTerm) -> Self {
        self.notes.push(format!("متوقع: {}", expected));
        self.notes.push(format!("وجد: {}", found));
        self
    }

    /// Stable classification for parity testing (G7).
    pub fn classification(&self) -> SemanticClassification {
        self.code.classification()
    }
}

impl fmt::Display for TypeDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "[{}] {}", self.code.as_tooling_code(), self.message)
    }
}

// ── Conversion: TypeError → TypeDiagnostic ─────────────────────────────

impl From<TypeError> for TypeDiagnostic {
    fn from(err: TypeError) -> Self {
        match err {
            TypeError::Mismatch {
                expected,
                found,
                origin,
            } => {
                let msg = format!(
                    "نوع غير متطابق في {}: متوقع `{}`، وجد `{}`",
                    origin, expected, found
                );
                TypeDiagnostic::new(TypeDiagnosticCode::TypeMismatch, msg)
                    .with_origin(origin)
                    .with_expected_found(&expected, &found)
            }
            TypeError::UnsolvedTypeVar(id) => {
                let msg = format!("لا يمكن استنتاج نوع المتغير α{}", id);
                TypeDiagnostic::new(TypeDiagnosticCode::UnsolvedTypeVar, msg)
                    .with_note(format!("المتغير α{} لم يتم حله من المُحلل", id))
            }
            TypeError::OccursCheck { var_id, occurs_in } => {
                let msg = format!(
                    "فشل فحص الوجود: α{} يظهر داخل `{}` (نوع لا نهائي)",
                    var_id, occurs_in
                );
                TypeDiagnostic::new(TypeDiagnosticCode::OccursCheck, msg)
            }
            TypeError::TraitNotImplemented {
                type_name,
                trait_name,
            } => {
                let msg = format!(
                    "النوع `{}` لا يطبق السمة `{}` المطلوبة",
                    type_name, trait_name
                );
                TypeDiagnostic::new(TypeDiagnosticCode::TraitNotImplemented, msg)
            }
            TypeError::CyclicTypeVar(vars) => {
                let msg = format!("دورة في متغيرات الأنواع: {:?}", vars);
                TypeDiagnostic::new(TypeDiagnosticCode::CyclicTypeVar, msg)
            }
            TypeError::InferenceFailed(msg_str) => {
                let msg = format!("فشل استنتاج الأنواع: {}", msg_str);
                TypeDiagnostic::new(TypeDiagnosticCode::InferenceFailed, msg)
            }
            TypeError::MultipleTypeVars(vars) => {
                let msg = format!("متغيرات نوع متعددة في تعبير واحد: {:?}", vars);
                TypeDiagnostic::new(TypeDiagnosticCode::CannotInferExpression, msg)
            }
            TypeError::CannotInfer(msg_str) => {
                let msg = format!("لا يمكن استنتاج النوع: {}", msg_str);
                TypeDiagnostic::new(TypeDiagnosticCode::CannotInferExpression, msg)
            }
        }
    }
}

// ── Conversion: TypeDiagnostic → Diagnostic (core engine) ──────────────

impl TypeDiagnostic {
    /// Convert to the core engine Diagnostic type.
    pub fn to_diagnostic(&self) -> Diagnostic {
        let mut diag = Diagnostic::new(self.code.as_error_code(), &self.message);
        diag.severity = self.severity;

        if let Some(span) = &self.primary_span {
            diag.primary_span = Some(*span);
        }

        for note in &self.notes {
            diag.notes.push(note.clone());
        }

        for rel in &self.related {
            let style = match rel.style {
                RelatedSpanStyle::Primary => LabelStyle::Primary,
                RelatedSpanStyle::Secondary => LabelStyle::Secondary,
                _ => LabelStyle::Secondary,
            };
            diag.labels.push(Label {
                span: rel.span,
                message: rel.message.clone(),
                style,
            });
        }

        diag
    }
}

// ── Conversion: TypeDiagnostic → ToolingDiagnostic (LSP) ───────────────

impl TypeDiagnostic {
    /// Convert to the LSP tooling diagnostic contract.
    pub fn to_tooling(&self) -> ToolingDiagnostic {
        let severity = match self.severity {
            Severity::Error => ToolingSeverity::Error,
            Severity::Warning => ToolingSeverity::Warning,
            Severity::Note => ToolingSeverity::Note,
            Severity::Help => ToolingSeverity::Help,
        };

        let range = self
            .primary_span
            .map(|s| {
                ToolingRange::new(
                    (s.start.line as u32).saturating_sub(1), // 1-based → 0-based
                    (s.start.column as u32).saturating_sub(1),
                    (s.end.line as u32).saturating_sub(1),
                    (s.end.column as u32).saturating_sub(1),
                )
            })
            .unwrap_or_else(|| ToolingRange::new(0, 0, 0, 0));

        let related = self
            .related
            .iter()
            .map(|r| ToolingRelatedInfo {
                message: r.message.clone(),
                range: ToolingRange::new(
                    (r.span.start.line as u32).saturating_sub(1),
                    (r.span.start.column as u32).saturating_sub(1),
                    (r.span.end.line as u32).saturating_sub(1),
                    (r.span.end.column as u32).saturating_sub(1),
                ),
            })
            .collect();

        let diag = ToolingDiagnostic {
            severity,
            message: self.message.clone(),
            range,
            code: Some(self.code.as_tooling_code().to_string()),
            source: None,
            related_information: related,
        };
        diag
    }
}

// ── Convenience Constructors ───────────────────────────────────────────

impl TypeDiagnostic {
    pub fn type_mismatch(expected: TypeTerm, found: TypeTerm, origin: ConstraintOrigin) -> Self {
        let msg = format!(
            "نوع غير متطابق في {}: متوقع `{}`، وجد `{}`",
            origin, expected, found
        );
        TypeDiagnostic::new(TypeDiagnosticCode::TypeMismatch, msg)
            .with_origin(origin)
            .with_expected_found(&expected, &found)
    }

    pub fn trait_not_implemented(type_name: String, trait_name: String) -> Self {
        let msg = format!(
            "النوع `{}` لا يطبق السمة `{}` المطلوبة",
            type_name, trait_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::TraitNotImplemented, msg)
    }

    pub fn trait_method_missing(
        trait_name: String,
        method_name: String,
        type_name: String,
    ) -> Self {
        let msg = format!(
            "الدالة `{}` مطلوبة في السمة `{}` لكنها غير موجودة في النوع `{}`",
            method_name, trait_name, type_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::TraitMethodMissing, msg)
    }

    pub fn super_trait_missing(type_name: String, trait_name: String, super_trait: String) -> Self {
        let msg = format!(
            "النوع `{}` لا يطبق السمة الأم `{}` المطلوبة للسمة `{}`",
            type_name, super_trait, trait_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::SuperTraitMissing, msg).with_note(format!(
            "السمة `{}` تتطلب `{}` كحد أدنى",
            trait_name, super_trait
        ))
    }

    pub fn associated_type_missing(trait_name: String, assoc_name: String) -> Self {
        let msg = format!(
            "النوع المرتبط `{}` مفقود في السمة `{}`",
            assoc_name, trait_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::AssociatedTypeMissing, msg)
    }

    pub fn associated_type_mismatch(
        trait_name: String,
        assoc_name: String,
        expected: String,
        found: String,
    ) -> Self {
        let msg = format!(
            "عدم تطابق النوع المرتبط `{}` في السمة `{}`: متوقع `{}`، وجد `{}`",
            assoc_name, trait_name, expected, found
        );
        TypeDiagnostic::new(TypeDiagnosticCode::AssociatedTypeMismatch, msg)
            .with_note(format!("المتوقع من السمة: {}", expected))
            .with_note(format!("النوع الموجود: {}", found))
    }

    pub fn associated_type_not_resolved(
        trait_name: String,
        type_name: String,
        assoc_name: String,
    ) -> Self {
        let msg = format!(
            "تعذر حل النوع المرتبط `{}::` `{}` — لا يوجد تطبيق صالح",
            type_name, assoc_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::AssociatedTypeNotResolved, msg)
            .with_note(format!("السمة المطلوبة: {}", trait_name))
    }

    pub fn method_not_found(type_name: String, method_name: String) -> Self {
        let msg = format!(
            "الدالة `{}` غير موجودة في النوع `{}` ولا في سماته",
            method_name, type_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::MethodNotFound, msg)
    }

    pub fn method_found_via_super_trait(
        type_name: String,
        method_name: String,
        via_trait: String,
    ) -> Self {
        let msg = format!(
            "الدالة `{}` موجودة في النوع `{}` عبر السمة الأم `{}`",
            method_name, type_name, via_trait
        );
        TypeDiagnostic::new(TypeDiagnosticCode::MethodFoundViaSuperTrait, msg)
    }

    pub fn generic_arity_mismatch(type_name: String, expected: usize, found: usize) -> Self {
        let msg = format!(
            "عدد معاملات الأنواع غير متطابق لـ `{}`: متوقع {}، وجد {}",
            type_name, expected, found
        );
        TypeDiagnostic::new(TypeDiagnosticCode::GenericArityMismatch, msg)
    }

    pub fn generic_bound_not_satisfied(type_name: String, bound: String) -> Self {
        let msg = format!("الحد `{}` غير محقق للنوع `{}`", bound, type_name);
        TypeDiagnostic::new(TypeDiagnosticCode::GenericBoundNotSatisfied, msg)
    }

    pub fn cannot_infer_generic(param_name: String) -> Self {
        let msg = format!(
            "لا يمكن استنتاج معامل النوع `{}` — أضف تسمية نوع صريحة",
            param_name
        );
        TypeDiagnostic::new(TypeDiagnosticCode::CannotInferGeneric, msg)
    }

    pub fn unknown_genuinely_unresolved(context: String) -> Self {
        let msg = format!(
            "نوع غير معروف: لا يمكن استنتاج `{}` — السبب: {}",
            "?", context
        );
        TypeDiagnostic::new(TypeDiagnosticCode::UnknownIsGenuinelyUnresolved, msg)
            .with_note("هذا ليس خطأ داخليًا — النوع غير معروف فعليًا")
    }
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
use crate::diagnostic::DiagnosticCategory;
    use super::*;
    use crate::type_inference::error::{ConstraintOrigin, PrimitiveType, TypeTerm};

    #[test]
    fn test_code_stability() {
        // Verify discriminants are stable — never renumber
        assert_eq!(TypeDiagnosticCode::TypeMismatch as u16, 1);
        assert_eq!(TypeDiagnosticCode::TraitNotImplemented as u16, 10);
        assert_eq!(TypeDiagnosticCode::MethodNotFound as u16, 30);
        assert_eq!(TypeDiagnosticCode::UnknownIsGenuinelyUnresolved as u16, 50);
    }

    #[test]
    fn test_tooling_codes_are_distinct() {
        let codes = [
            TypeDiagnosticCode::TypeMismatch.as_tooling_code(),
            TypeDiagnosticCode::TraitNotImplemented.as_tooling_code(),
            TypeDiagnosticCode::TraitMethodMissing.as_tooling_code(),
            TypeDiagnosticCode::SuperTraitMissing.as_tooling_code(),
            TypeDiagnosticCode::MethodNotFound.as_tooling_code(),
            TypeDiagnosticCode::GenericArityMismatch.as_tooling_code(),
            TypeDiagnosticCode::UnknownIsGenuinelyUnresolved.as_tooling_code(),
        ];
        let set: std::collections::HashSet<_> = codes.iter().collect();
        assert_eq!(set.len(), codes.len(), "tooling codes must be distinct");
    }

    #[test]
    fn test_type_mismatch_diagnostic() {
        let d = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
            ConstraintOrigin::Assignment,
        );
        assert_eq!(d.code, TypeDiagnosticCode::TypeMismatch);
        assert_eq!(d.severity, Severity::Error);
        assert!(d.message.contains("عدد"));
        assert!(d.message.contains("نص"));
        assert!(d.notes.len() >= 2); // expected + found notes
    }

    #[test]
    fn test_to_diagnostic_preserves_code() {
        let td = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Boolean),
            TypeTerm::Primitive(PrimitiveType::Number),
            ConstraintOrigin::LetBinding,
        );
        let d = td.to_diagnostic();
        assert_eq!(d.code.category, DiagnosticCategory::Type);
        assert!(d.primary_span.is_none()); // no span set
        assert!(!d.notes.is_empty());
    }

    #[test]
    fn test_to_tooling_preserves_code() {
        let td = TypeDiagnostic::trait_not_implemented("شخص".into(), "قابل_للطباعة".into());
        let tool = td.to_tooling();
        assert_eq!(tool.code, Some("E-TRAIT-010".to_string()));
        assert_eq!(tool.severity, ToolingSeverity::Error);
        assert!(tool.message.contains("شخص"));
    }

    #[test]
    fn test_unknown_is_genuinely_unresolved() {
        let td = TypeDiagnostic::unknown_genuinely_unresolved("Future غير مدعوم".into());
        assert_eq!(td.code, TypeDiagnosticCode::UnknownIsGenuinelyUnresolved);
        assert_eq!(
            td.classification(),
            SemanticClassification::UnknownGenuinelyUnresolved
        );
        assert!(td.notes.iter().any(|n| n.contains("ليس خطأ داخليًا")));
    }

    #[test]
    fn test_method_found_via_super_trait_is_note() {
        let td = TypeDiagnostic::method_found_via_super_trait(
            "person".into(),
            "print".into(),
            "Printable".into(),
        );
        assert_eq!(td.severity, Severity::Note);
        assert_eq!(td.code, TypeDiagnosticCode::MethodFoundViaSuperTrait);
    }

    #[test]
    fn test_display_format() {
        let td = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Str),
            TypeTerm::Primitive(PrimitiveType::Number),
            ConstraintOrigin::Return,
        );
        let s = format!("{}", td);
        assert!(s.starts_with("[E-TYPE-001]"));
    }

    #[test]
    fn test_classification_parity() {
        // Two different diagnostics with same code must have same classification
        let d1 = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
            ConstraintOrigin::Assignment,
        );
        let d2 = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Boolean),
            TypeTerm::Primitive(PrimitiveType::Number),
            ConstraintOrigin::Return,
        );
        assert_eq!(d1.classification(), d2.classification());
    }

    #[test]
    fn test_from_type_error_mismatch() {
        let te = TypeError::Mismatch {
            expected: TypeTerm::Primitive(PrimitiveType::Number),
            found: TypeTerm::Primitive(PrimitiveType::Str),
            origin: ConstraintOrigin::FunctionCall,
        };
        let td: TypeDiagnostic = te.into();
        assert_eq!(td.code, TypeDiagnosticCode::TypeMismatch);
        assert_eq!(td.classification(), SemanticClassification::TypeMismatch);
    }

    #[test]
    fn test_from_type_error_trait_not_implemented() {
        let te = TypeError::TraitNotImplemented {
            type_name: "شخص".into(),
            trait_name: "قابل_للطباعة".into(),
        };
        let td: TypeDiagnostic = te.into();
        assert_eq!(td.code, TypeDiagnosticCode::TraitNotImplemented);
    }

    #[test]
    fn test_span_roundtrip() {
        let span = Span::new(5, 10);
        let td = TypeDiagnostic::type_mismatch(
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
            ConstraintOrigin::Assignment,
        )
        .with_span(span);

        assert_eq!(td.primary_span, Some(span));

        let tool = td.to_tooling();
        assert_eq!(tool.range.start_line, 4); // 0-based
        assert_eq!(tool.range.start_character, 9);
    }
}
