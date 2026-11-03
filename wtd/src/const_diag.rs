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
use crate::diagnostic::{DiagnosticCategory, ErrorCode};

// ── The fixed code table (RFC C2 §7) ───────────────────────────────────

/// E20013 — the expression is not a const expression.
pub const E_NOT_CONST: u16 = 13;
/// E20014 — unsigned (u64) overflow/underflow during const evaluation.
pub const E_OVERFLOW: u16 = 14;
/// E20015 — division or remainder by zero.
pub const E_DIVISION_BY_ZERO: u16 = 15;
/// E20016 — unknown name in a const expression.
pub const E_UNKNOWN_NAME: u16 = 16;
/// E20017 — type mismatch / invalid operation in a const expression.
pub const E_INVALID_OPERATION: u16 = 17;

/// The full C2 diagnostic code table: (code, category, role).
pub const C2_CODE_TABLE: &[(u16, DiagnosticCategory, &str)] = &[
    (
        E_NOT_CONST,
        DiagnosticCategory::Type,
        "not a const expression",
    ),
    (
        E_OVERFLOW,
        DiagnosticCategory::Type,
        "u64 overflow/underflow",
    ),
    (
        E_DIVISION_BY_ZERO,
        DiagnosticCategory::Type,
        "division/remainder by zero",
    ),
    (
        E_UNKNOWN_NAME,
        DiagnosticCategory::Type,
        "unknown name in const expression",
    ),
    (
        E_INVALID_OPERATION,
        DiagnosticCategory::Type,
        "type mismatch / invalid operation",
    ),
];

/// Map a `ConstError` produced by the const-eval engine to its stable code.
pub fn const_error_to_code(err: &ConstError) -> ErrorCode {
    match err {
        ConstError::NotConstExpression => ErrorCode::type_error(E_NOT_CONST),
        ConstError::Overflow => ErrorCode::type_error(E_OVERFLOW),
        ConstError::DivisionByZero => ErrorCode::type_error(E_DIVISION_BY_ZERO),
        ConstError::UnknownConstant(_) => ErrorCode::type_error(E_UNKNOWN_NAME),
        ConstError::InvalidOperation | ConstError::TypeMismatch => {
            ErrorCode::type_error(E_INVALID_OPERATION)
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
            ErrorCode::type_error(13)
        );
        assert_eq!(
            const_error_to_code(&ConstError::Overflow),
            ErrorCode::type_error(14)
        );
        assert_eq!(
            const_error_to_code(&ConstError::DivisionByZero),
            ErrorCode::type_error(15)
        );
        assert_eq!(
            const_error_to_code(&ConstError::UnknownConstant("ي".to_string())),
            ErrorCode::type_error(16)
        );
        assert_eq!(
            const_error_to_code(&ConstError::InvalidOperation),
            ErrorCode::type_error(17)
        );
        assert_eq!(
            const_error_to_code(&ConstError::TypeMismatch),
            ErrorCode::type_error(17)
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
