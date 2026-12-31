//! AO-LEGACY-STR-MUL-ACCEPT-01 (#174)
//!
//! The default (legacy) route typed `نص * نص` as Number and MIR lowering
//! emitted `ptrtoint` + `mul` on two string pointers: the program compiled,
//! ran, and printed a meaningless integer. The arena route already rejected
//! the same shape (semantic_arena.rs `visit_infix_expression`: `- * / %`
//! require numeric operands), so this was a legacy capability/soundness gap.
//!
//! The repair mirrors the arena rule in `src/semantic/mod.rs`: for `- * / %`
//! an operand that resolved to a non-numeric type is an E20003 TypeMismatch;
//! Unknown/TypeVar operands stay lenient, exactly as in the arena.
//!
//! Every cell runs the LEGACY analyzer directly (not `shahin::check`, which
//! would pass because the arena rejects first), plus one parity cell on the
//! shared entry point.

use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;

const SIGN: &str = "ao_legacy_str_arith_reject_01";

fn legacy_errors(source: &str) -> Vec<String> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        assert!(
            parser.errors().is_empty(),
            "[{}] fixture failed to parse: {:?}",
            SIGN,
            parser.errors()
        );
        let normalized = normalize_program(&program);
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);
        analyzer.errors()
    })
}

fn program(body: &str) -> String {
    format!("دالة main() -> عدد {{ {} ارجع 0 }}", body)
}

/// Measured 2026-11-09 before the repair: legacy accepted all four and
/// generated an executable whose result was `ptrtoint(x) op ptrtoint(y)`.
#[test]
fn string_arithmetic_is_rejected_on_legacy() {
    for op in ["-", "*", "/", "%"] {
        let src = program(&format!(
            "متغير س = \"سلام\"; متغير ص = \"عالم\"; متغير ع = س {} ص;",
            op
        ));
        let errors = legacy_errors(&src);
        assert!(
            !errors.is_empty(),
            "[{}] legacy accepted `نص {} نص` (expected a numeric-operand reject)",
            SIGN,
            op
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("تتطلب أرقاماً") && e.contains("ليس نص")),
            "[{}] `{}` reject lacks the numeric-operand message: {:?}",
            SIGN,
            op,
            errors
        );
    }
}

/// One string operand is enough — the check is per operand, as in the arena.
#[test]
fn mixed_string_numeric_is_rejected_per_operand() {
    let src = program("متغير س = \"سلام\"; متغير ع = س * 2;");
    let errors = legacy_errors(&src);
    assert_eq!(
        errors.iter().filter(|e| e.contains("تتطلب أرقاماً")).count(),
        1,
        "[{}] expected exactly one numeric-operand reject: {:?}",
        SIGN,
        errors
    );
}

/// Controls that must stay ACCEPT: string concatenation (RC2) and every
/// numeric spelling of the four operators.
#[test]
fn legal_operations_stay_accepted() {
    let concat = program("متغير س = \"سلام\"; متغير ص = \"عالم\"; متغير ع = س + ص;");
    assert!(
        legacy_errors(&concat).is_empty(),
        "[{}] `نص + نص` must stay accepted: {:?}",
        SIGN,
        legacy_errors(&concat)
    );

    for op in ["-", "*", "/", "%"] {
        let ints = program(&format!("متغير س = 9; متغير ص = 2; متغير ع = س {} ص;", op));
        assert!(
            legacy_errors(&ints).is_empty(),
            "[{}] `عدد {} عدد` must stay accepted",
            SIGN,
            op
        );
        let floats = program(&format!(
            "متغير س = 9.5; متغير ص = 2.0; متغير ع = س {} ص;",
            op
        ));
        assert!(
            legacy_errors(&floats).is_empty(),
            "[{}] `عشري {} عشري` must stay accepted",
            SIGN,
            op
        );
    }
}

/// Parity cell on the shared entry point (arena rejects first; this pins that
/// the union still rejects, i.e. the repair did not open a new path).
#[test]
fn shared_check_still_rejects_string_arithmetic() {
    for op in ["-", "*", "/", "%"] {
        let src = program(&format!(
            "متغير س = \"سلام\"; متغير ص = \"عالم\"; متغير ع = س {} ص;",
            op
        ));
        assert!(
            shahin::check(&src).is_err(),
            "[{}] shahin::check accepted `نص {} نص`",
            SIGN,
            op
        );
    }
}
