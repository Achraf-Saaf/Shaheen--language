// I6.5c — Unified Trait Diagnostics
//
// This module is a pure diagnostic layer for trait-related errors.
// It defines:
//   - TraitDiagnosticId — stable enum discriminants (NEVER renumber)
//   - TraitDiagnostic   — structured diagnostic data (not formatted text)
//   - Constructors      — pure functions, no resolution logic
//   - From<CoherenceError> — removes duplicated formatting
//
// RESOLUTION LOGIC IS FORBIDDEN HERE.
// Resolution → Reason → Diagnostic  (this layer is the last step)

use crate::diagnostic::ErrorCode;

/// Stable identifier for each trait-related diagnostic category.
///
/// These discriminants are part of the external API.
/// DO NOT reorder or renumber — append new variants at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TraitDiagnosticId {
    TraitNotImplemented = 0,
    MissingTraitBound = 1,
    MissingTraitMethod = 2,
    SuperTraitNotImplemented = 3,
    DuplicateImpl = 4,
    OverlappingImpl = 5,
    AssociatedTypeMissing = 6,
    AssociatedTypeMismatch = 7,
    MethodResolutionFailed = 8,
    UnresolvedTraitCall = 9,
    CoherenceViolation = 10,
    /// I9.4 (D2): ambiguous method call — a tie at the best candidate rank.
    AmbiguousMethodCall = 11,
}

/// Structured diagnostic for a trait-related error.
///
/// Pure data — no formatting in the fields.
/// Use `message()` to get a human-readable Arabic string.
/// Use `code()` to get the stable ErrorCode.
#[derive(Debug, Clone)]
pub struct TraitDiagnostic {
    pub id: TraitDiagnosticId,
    pub trait_name: Option<String>,
    pub type_name: Option<String>,
    pub method_name: Option<String>,
    pub note: Option<String>,
    /// I9.4: best candidate rank at which the tie occurred (AmbiguousMethodCall).
    pub best_rank: Option<u8>,
    /// I9.4: candidate names in deterministic order (AmbiguousMethodCall).
    pub candidates: Vec<String>,
}

impl TraitDiagnostic {
    /// Stable error code for this diagnostic.
    pub fn code(&self) -> ErrorCode {
        match self.id {
            TraitDiagnosticId::TraitNotImplemented => codes::TRAIT_NOT_IMPLEMENTED,
            TraitDiagnosticId::MissingTraitBound => codes::TRAIT_MISSING_BOUND,
            TraitDiagnosticId::MissingTraitMethod => codes::TRAIT_MISSING_METHOD,
            TraitDiagnosticId::SuperTraitNotImplemented => codes::TRAIT_SUPER_NOT_IMPLEMENTED,
            TraitDiagnosticId::DuplicateImpl => codes::TRAIT_DUPLICATE_IMPL,
            TraitDiagnosticId::OverlappingImpl => codes::TRAIT_OVERLAPPING_IMPL,
            TraitDiagnosticId::AssociatedTypeMissing => codes::TRAIT_ASSOC_TYPE_MISSING,
            TraitDiagnosticId::AssociatedTypeMismatch => codes::TRAIT_ASSOC_TYPE_MISMATCH,
            TraitDiagnosticId::MethodResolutionFailed => codes::TRAIT_METHOD_RESOLUTION_FAILED,
            TraitDiagnosticId::UnresolvedTraitCall => codes::TRAIT_UNRESOLVED_CALL,
            TraitDiagnosticId::CoherenceViolation => codes::TRAIT_COHERENCE_VIOLATION,
            TraitDiagnosticId::AmbiguousMethodCall => codes::TRAIT_AMBIGUOUS_CALL,
        }
    }

    /// Human-readable Arabic error message.
    /// Formatting is localized here; fields contain raw data.
    pub fn message(&self) -> String {
        match &self.id {
            TraitDiagnosticId::TraitNotImplemented => {
                format!(
                    "النوع '{}' لا يطبق السمة '{}' المطلوبة",
                    self.type_name.as_deref().unwrap_or("?"),
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::MissingTraitBound => {
                format!(
                    "النوع '{}' لا يطبق الحد '{}'",
                    self.type_name.as_deref().unwrap_or("?"),
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::MissingTraitMethod => {
                format!(
                    "الدالة '{}' مطلوبة في السمة '{}' لكنها غير مُطبَّقة",
                    self.method_name.as_deref().unwrap_or("?"),
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::SuperTraitNotImplemented => {
                format!(
                    "النوع '{}' لا يطبق جميع متطلبات السمات الأم للسمة '{}'",
                    self.type_name.as_deref().unwrap_or("?"),
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::DuplicateImpl => {
                let base = format!(
                    "تطبيق مكرر للصفة '{}' للنوع '{}'",
                    self.trait_name.as_deref().unwrap_or("?"),
                    self.type_name.as_deref().unwrap_or("?"),
                );
                match &self.note {
                    Some(note) => format!("{}: {}", base, note),
                    None => base,
                }
            }
            TraitDiagnosticId::OverlappingImpl => {
                let note = self.note.as_deref().unwrap_or("?");
                format!(
                    "تداخل تطبيق الصفة '{}': {}",
                    self.trait_name.as_deref().unwrap_or("?"),
                    note,
                )
            }
            TraitDiagnosticId::AssociatedTypeMissing => {
                format!(
                    "النوع المرتبط مفقود في السمة '{}'",
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::AssociatedTypeMismatch => {
                format!(
                    "عدم تطابق النوع المرتبط في السمة '{}'",
                    self.trait_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::MethodResolutionFailed => {
                format!(
                    "الطريقة '{}' غير موجودة في النوع '{}' ولا في سماته",
                    self.method_name.as_deref().unwrap_or("?"),
                    self.type_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::UnresolvedTraitCall => {
                format!(
                    "تعذر حل استدعاء السمة '{}' — لم يتم العثور على تطبيق ملموس",
                    self.method_name.as_deref().unwrap_or("?"),
                )
            }
            TraitDiagnosticId::CoherenceViolation => {
                format!(
                    "انتهاك تناسق السمة: {}",
                    self.note.as_deref().unwrap_or("انتهاك غير معروف"),
                )
            }
            TraitDiagnosticId::AmbiguousMethodCall => {
                let count = self.candidates.len();
                let rank = self
                    .best_rank
                    .map_or_else(|| "?".to_string(), |r| r.to_string());
                let names = if self.candidates.is_empty() {
                    "".to_string()
                } else {
                    format!(": [{}]", self.candidates.join("، "))
                };
                format!(
                    "استدعاء غامض للطريقة '{}' على النوع '{}': السمة '{}' لها {} مرشحين على أفضل مرتبة {}{}. أضف قيدًا أو تطبيقًا ملموسًا للحسم",
                    self.method_name.as_deref().unwrap_or("?"),
                    self.type_name.as_deref().unwrap_or("?"),
                    self.trait_name.as_deref().unwrap_or("?"),
                    count,
                    rank,
                    names,
                )
            }
        }
    }

    // ── Pure constructors ──

    pub fn trait_not_implemented(ty: String, trait_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::TraitNotImplemented,
            type_name: Some(ty),
            trait_name: Some(trait_name),
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn missing_trait_bound(ty: String, trait_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::MissingTraitBound,
            type_name: Some(ty),
            trait_name: Some(trait_name),
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn missing_trait_method(trait_name: String, method_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::MissingTraitMethod,
            trait_name: Some(trait_name),
            method_name: Some(method_name),
            type_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn super_trait_not_implemented(ty: String, trait_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::SuperTraitNotImplemented,
            type_name: Some(ty),
            trait_name: Some(trait_name),
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn duplicate_impl(trait_name: String, type_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::DuplicateImpl,
            trait_name: Some(trait_name),
            type_name: Some(type_name),
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn overlapping_impl(trait_name: String, types_description: String) -> Self {
        Self {
            id: TraitDiagnosticId::OverlappingImpl,
            trait_name: Some(trait_name),
            note: Some(types_description),
            type_name: None,
            method_name: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn associated_type_missing(trait_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::AssociatedTypeMissing,
            trait_name: Some(trait_name),
            type_name: None,
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn associated_type_mismatch(trait_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::AssociatedTypeMismatch,
            trait_name: Some(trait_name),
            type_name: None,
            method_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn method_resolution_failed(ty: String, method_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::MethodResolutionFailed,
            type_name: Some(ty),
            method_name: Some(method_name),
            trait_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn unresolved_trait_call(method_name: String) -> Self {
        Self {
            id: TraitDiagnosticId::UnresolvedTraitCall,
            method_name: Some(method_name),
            trait_name: None,
            type_name: None,
            note: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    pub fn coherence_violation(note: String) -> Self {
        Self {
            id: TraitDiagnosticId::CoherenceViolation,
            note: Some(note),
            trait_name: None,
            type_name: None,
            method_name: None,
            best_rank: None,
            candidates: vec![],
        }
    }

    /// I9.4 (D2): an ambiguous method call — candidates tied at the best rank.
    /// `candidates` is the deterministically-ordered tie list (D3).
    pub fn ambiguous_method_call(
        trait_name: String,
        type_name: String,
        method_name: String,
        best_rank: u8,
        candidates: Vec<String>,
    ) -> Self {
        Self {
            id: TraitDiagnosticId::AmbiguousMethodCall,
            trait_name: Some(trait_name),
            type_name: Some(type_name),
            method_name: Some(method_name),
            note: None,
            best_rank: Some(best_rank),
            candidates,
        }
    }
}

// ── Conversion from CoherenceError ──

impl From<crate::trait_checker::CoherenceError> for TraitDiagnostic {
    fn from(err: crate::trait_checker::CoherenceError) -> Self {
        match err {
            crate::trait_checker::CoherenceError::DuplicateImpl {
                trait_name,
                type_name,
            } => TraitDiagnostic::duplicate_impl(trait_name, type_name),
            crate::trait_checker::CoherenceError::Overlap {
                trait_name,
                first_type,
                second_type,
            } => {
                let types_description =
                    format!("النوعان '{}' و '{}' يتطابقان", first_type, second_type);
                TraitDiagnostic::overlapping_impl(trait_name, types_description)
            }
        }
    }
}

impl From<&crate::trait_checker::CoherenceError> for TraitDiagnostic {
    fn from(err: &crate::trait_checker::CoherenceError) -> Self {
        match err {
            crate::trait_checker::CoherenceError::DuplicateImpl {
                trait_name,
                type_name,
            } => TraitDiagnostic::duplicate_impl(trait_name.clone(), type_name.clone()),
            crate::trait_checker::CoherenceError::Overlap {
                trait_name,
                first_type,
                second_type,
            } => {
                let types_description =
                    format!("النوعان '{}' و '{}' يتطابقان", first_type, second_type);
                TraitDiagnostic::overlapping_impl(trait_name.clone(), types_description)
            }
        }
    }
}

// ── Error codes (Type category) ──

mod codes {
    use crate::diagnostic::ErrorCode;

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
}

// ── Tests ──

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trait_not_implemented_constructor() {
        let d = TraitDiagnostic::trait_not_implemented("شخص".into(), "قابل_للطباعة".into());
        assert_eq!(d.id, TraitDiagnosticId::TraitNotImplemented);
        assert_eq!(d.type_name.as_deref(), Some("شخص"));
        assert_eq!(d.trait_name.as_deref(), Some("قابل_للطباعة"));
        let msg = d.message();
        assert!(msg.contains("شخص"), "msg: {msg}");
        assert!(msg.contains("قابل_للطباعة"), "msg: {msg}");
    }

    #[test]
    fn test_duplicate_impl_constructor() {
        let d = TraitDiagnostic::duplicate_impl("قابل_للطباعة".into(), "شخص".into());
        assert_eq!(d.id, TraitDiagnosticId::DuplicateImpl);
        assert!(d.message().contains("مكرر"));
    }

    #[test]
    fn test_overlap_constructor() {
        let d = TraitDiagnostic::overlapping_impl(
            "قابل_للطباعة".into(),
            "النوعان 'شخص' و 'حيوان' يتطابقان".into(),
        );
        assert_eq!(d.id, TraitDiagnosticId::OverlappingImpl);
        assert!(d.message().contains("تداخل"));
    }

    #[test]
    fn test_missing_trait_method_constructor() {
        let d = TraitDiagnostic::missing_trait_method("قابل_للطباعة".into(), "اطبع".into());
        assert_eq!(d.id, TraitDiagnosticId::MissingTraitMethod);
        assert!(d.message().contains("اطبع"));
    }

    #[test]
    fn test_method_resolution_failed_constructor() {
        let d = TraitDiagnostic::method_resolution_failed("شخص".into(), "اطبع".into());
        assert_eq!(d.id, TraitDiagnosticId::MethodResolutionFailed);
        assert!(d.message().contains("اطبع"));
    }

    #[test]
    fn test_unresolved_trait_call_constructor() {
        let d = TraitDiagnostic::unresolved_trait_call("Trait@method".into());
        assert_eq!(d.id, TraitDiagnosticId::UnresolvedTraitCall);
        assert!(d.message().contains("Trait@method"));
    }

    #[test]
    fn test_coherence_violation_constructor() {
        let d = TraitDiagnostic::coherence_violation("انتهاك قاعدة orphan".into());
        assert_eq!(d.id, TraitDiagnosticId::CoherenceViolation);
        assert!(d.message().contains("orphan"));
    }

    #[test]
    fn test_diagnostic_ids_are_stable() {
        assert_eq!(TraitDiagnosticId::TraitNotImplemented as u8, 0);
        assert_eq!(TraitDiagnosticId::MissingTraitBound as u8, 1);
        assert_eq!(TraitDiagnosticId::MissingTraitMethod as u8, 2);
        assert_eq!(TraitDiagnosticId::SuperTraitNotImplemented as u8, 3);
        assert_eq!(TraitDiagnosticId::DuplicateImpl as u8, 4);
        assert_eq!(TraitDiagnosticId::OverlappingImpl as u8, 5);
        assert_eq!(TraitDiagnosticId::AssociatedTypeMissing as u8, 6);
        assert_eq!(TraitDiagnosticId::AssociatedTypeMismatch as u8, 7);
        assert_eq!(TraitDiagnosticId::MethodResolutionFailed as u8, 8);
        assert_eq!(TraitDiagnosticId::UnresolvedTraitCall as u8, 9);
        assert_eq!(TraitDiagnosticId::CoherenceViolation as u8, 10);
        // I9.4 (D2): appended — never renumber 0..10.
        assert_eq!(TraitDiagnosticId::AmbiguousMethodCall as u8, 11);
    }

    // ═══════════════════════════════════════════════════════════════
    // I9.4 — Diagnostic Polish (Ambiguous / Coherence)
    // Negative tests written BEFORE the implementation (TDD — red now).
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_i9_4_ambiguous_method_call_constructor() {
        // T1 (RFC §6): AmbiguousMethodCall = 11 → E20012. Message lists the
        // candidates in the given deterministic order and names the best rank.
        let d = TraitDiagnostic::ambiguous_method_call(
            "قابل_للوصف".into(),
            "مصفوفة<عدد>".into(),
            "وصف".into(),
            3,
            vec!["وصف__impl_a".into(), "وصف__impl_b".into()],
        );
        assert_eq!(d.id, TraitDiagnosticId::AmbiguousMethodCall);
        assert_eq!(
            d.code().to_string(),
            "E20012",
            "AmbiguousMethodCall must render E20012"
        );

        let msg = d.message();
        assert!(
            msg.contains("غامض"),
            "Arabic word for ambiguous: msg: {msg}"
        );
        assert!(msg.contains("قابل_للوصف"), "msg: {msg}");
        assert!(msg.contains("مصفوفة<عدد>"), "msg: {msg}");
        assert!(msg.contains("وصف"), "msg: {msg}");

        // D3: candidates appear in the given (deterministic) order.
        let pos_a = msg.find("وصف__impl_a").expect("candidate a listed");
        let pos_b = msg.find("وصف__impl_b").expect("candidate b listed");
        assert!(
            pos_a < pos_b,
            "candidates must be listed in deterministic order: {msg}"
        );
    }

    #[test]
    fn test_i9_4_ambiguous_best_rank_reflected_in_message() {
        // T1 extension: the best rank and candidate count are visible.
        let d = TraitDiagnostic::ambiguous_method_call(
            "قابل_للوصف".into(),
            "قائمة<عدد>".into(),
            "وصف".into(),
            4,
            vec!["أ".into(), "ب".into(), "ج".into()],
        );
        let msg = d.message();
        assert!(msg.contains("3"), "candidate count visible: msg: {msg}");
        assert!(
            msg.contains('4') || msg.contains("4"),
            "best rank visible: msg: {msg}"
        );
        assert!(
            msg.contains("أ") && msg.contains("ب") && msg.contains("ج"),
            "all names: {msg}"
        );
    }

    #[test]
    fn test_error_codes_are_unique() {
        let d1 = TraitDiagnostic::trait_not_implemented("A".into(), "B".into());
        let d2 = TraitDiagnostic::duplicate_impl("A".into(), "B".into());
        assert_ne!(d1.code(), d2.code());
    }

    #[test]
    fn test_from_coherence_error_duplicate() {
        let ce = crate::trait_checker::CoherenceError::DuplicateImpl {
            trait_name: "قابل_للطباعة".into(),
            type_name: "شخص".into(),
        };
        let td: TraitDiagnostic = ce.into();
        assert_eq!(td.id, TraitDiagnosticId::DuplicateImpl);
        assert!(td.message().contains("مكرر"));
    }

    #[test]
    fn test_from_coherence_error_overlap() {
        let ce = crate::trait_checker::CoherenceError::Overlap {
            trait_name: "قابل_للطباعة".into(),
            first_type: "شخص".into(),
            second_type: "حيوان".into(),
        };
        let td: TraitDiagnostic = (&ce).into();
        assert_eq!(td.id, TraitDiagnosticId::OverlappingImpl);
        assert!(td.message().contains("تداخل"));
    }
}
