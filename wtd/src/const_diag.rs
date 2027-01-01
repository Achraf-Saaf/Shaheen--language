// ═══════════════════════════════════════════════════════════════════════
// C2 (D6) — Const-Evaluation Diagnostic Contract
//
// Fixes the E20013..E20017 table and defines exactly when each code fires.
// The const_eval engine stays pure: it returns `ConstError`. This layer maps
// each `ConstError` to its stable `ErrorCode` and a structured Arabic message,
// so const-eval failures surface as coded diagnostics — never as engine-only
// text strings.
//
//   E20013  NotConstExpression   — a non-const construct (e.g. a call) in a
//                                  const expression / const statement value.
//   E20014  Overflow             — unsigned (u64) overflow/underflow during
//                                  const evaluation (checked_add/sub/mul).
//   E20015  DivisionByZero       — division or remainder by zero.
//   E20016  UnknownConstant      — an unknown name referenced in a const expr.
//   E20017  InvalidOperation     — type mismatch / invalid op between operands.
// ═══════════════════════════════════════════════════════════════════════

use crate::const_eval::ConstError;
use crate::diagnostic::{DiagnosticCategory, ErrorCode, error_codes};

// ── The fixed code table (RFC C2 §7) ───────────────────────────────────

/// The full C2 diagnostic code table: (code, category, role).
pub const C2_CODE_TABLE: &[(u16, DiagnosticCategory, &str)] = &[
    (
        error_codes::CONST_NOT_CONST_EXPR.code,
        DiagnosticCategory::Type,
        "not a const expression",
    ),
    (
        error_codes::CONST_OVERFLOW.code,
        DiagnosticCategory::Type,
        "u64 overflow/underflow",
    ),
    (
        error_codes::CONST_DIVISION_BY_ZERO.code,
        DiagnosticCategory::Type,
        "division/remainder by zero",
    ),
    (
        error_codes::CONST_UNKNOWN_NAME.code,
        DiagnosticCategory::Type,
        "unknown name in const expression",
    ),
    (
        error_codes::CONST_INVALID_OPERATION.code,
        DiagnosticCategory::Type,
        "type mismatch / invalid operation",
    ),
];

/// Map a `ConstError` produced by the const-eval engine to its stable code.
pub fn const_error_to_code(err: &ConstError) -> ErrorCode {
    match err {
        ConstError::NotConstExpression => error_codes::CONST_NOT_CONST_EXPR,
        ConstError::Overflow => error_codes::CONST_OVERFLOW,
        ConstError::DivisionByZero => error_codes::CONST_DIVISION_BY_ZERO,
        ConstError::UnknownConstant(_) => error_codes::CONST_UNKNOWN_NAME,
        ConstError::InvalidOperation | ConstError::TypeMismatch => {
            error_codes::CONST_INVALID_OPERATION
        }
    }
}

/// Structured Arabic message for a `ConstError` (the contract text).
pub fn const_error_message(err: &ConstError) -> String {
    match err {
        ConstError::NotConstExpression => "التعبير ليس تعبيرًا ثابتًا (const expression)".to_string(),
        ConstError::Overflow => {
            "تجاوز في النطاق غير الموقّع (u64) أثناء تقييم التعبير الثابت".to_string()
        }
        ConstError::DivisionByZero => "القسمة أو باقي القسمة على صفر في تعبير ثابت".to_string(),
        ConstError::UnknownConstant(name) => {
            format!("اسم غير معرّف في تعبير ثابت: {}", name)
        }
        ConstError::InvalidOperation | ConstError::TypeMismatch => {
            "عملية غير صالحة أو عدم تطابق في الأنواع في تعبير ثابت".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry in the fixed table renders as the exact `[E200xx]` form
    /// that the CLI shows, and lives under the Type category.
    #[test]
    fn test_c2_d6_table_renders_as_e200xx() {
        for (code, category, _role) in C2_CODE_TABLE {
            let ec = ErrorCode::type_error(*code);
            assert_eq!(ec.category, *category);
            assert_eq!(ec.as_str(), format!("E20{:03}", code), "CLI display form");
        }
        // The table spans exactly 13..=17 with no gaps.
        let codes: Vec<u16> = C2_CODE_TABLE.iter().map(|(c, _, _)| *c).collect();
        assert_eq!(codes, vec![13, 14, 15, 16, 17]);
    }

    /// Every ConstError class maps to its contract code — E20015 fires only
    /// on division-by-zero, E20017 on the other invalid operations.
    #[test]
    fn test_c2_d6_error_to_code_mapping() {
        assert_eq!(
            const_error_to_code(&ConstError::NotConstExpression),
            error_codes::CONST_NOT_CONST_EXPR
        );
        assert_eq!(
            const_error_to_code(&ConstError::Overflow),
            error_codes::CONST_OVERFLOW
        );
        assert_eq!(
            const_error_to_code(&ConstError::DivisionByZero),
            error_codes::CONST_DIVISION_BY_ZERO
        );
        assert_eq!(
            const_error_to_code(&ConstError::UnknownConstant("ي".to_string())),
            error_codes::CONST_UNKNOWN_NAME
        );
        assert_eq!(
            const_error_to_code(&ConstError::InvalidOperation),
            error_codes::CONST_INVALID_OPERATION
        );
        assert_eq!(
            const_error_to_code(&ConstError::TypeMismatch),
            error_codes::CONST_INVALID_OPERATION
        );
    }

    /// Messages are structured (non-empty, Arabic) — a diagnostic, not an
    /// engine dump. Distinct-code classes have distinct texts; the two E20017
    /// classes (InvalidOperation / TypeMismatch) intentionally share one.
    #[test]
    fn test_c2_d6_messages_are_structured() {
        let cases = [
            ConstError::NotConstExpression,
            ConstError::Overflow,
            ConstError::DivisionByZero,
            ConstError::UnknownConstant("ي".to_string()),
            ConstError::InvalidOperation,
            ConstError::TypeMismatch,
        ];
        for c in cases {
            let msg = const_error_message(&c);
            assert!(!msg.trim().is_empty(), "message must not be empty: {c:?}");
        }
        // Distinct codes → distinct messages.
        let mut by_code: std::collections::HashMap<u16, String> = std::collections::HashMap::new();
        for c in [
            ConstError::NotConstExpression,
            ConstError::Overflow,
            ConstError::DivisionByZero,
            ConstError::UnknownConstant("ي".to_string()),
            ConstError::InvalidOperation,
        ] {
            let code = const_error_to_code(&c).code;
            by_code.insert(code, const_error_message(&c));
        }
        let distinct: std::collections::HashSet<String> = by_code.values().cloned().collect();
        assert_eq!(
            distinct.len(),
            by_code.len(),
            "each code must have its own message"
        );
        // The E20017 pair shares the contract text.
        assert_eq!(
            const_error_message(&ConstError::InvalidOperation),
            const_error_message(&ConstError::TypeMismatch)
        );
    }
}
