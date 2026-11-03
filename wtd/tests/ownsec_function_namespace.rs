// ═══════════════════════════════════════════════════════════════════════
// WP-L1a — a function body is its own ownership namespace.
//
// LocalIds are keyed by variable name, so an unscoped program-wide map made a
// callee's parameter or local the *same* local as the caller's same-named
// variable. Two consequences, both measured before this package:
//   * false Reject — `p_param`: the callee's own use of its parameter reported
//     `E30003` because the caller had moved its same-named local;
//   * false Accept — a callee that *declared* a name the caller had already
//     moved re-declared that LocalId, erasing the caller's moved state, so the
//     caller's later read of its own moved value went unreported.
//
// A name declared inside a function body now binds a fresh LocalId in that
// body's namespace; reads still resolve outward, so a closure capture and a
// reference to an enclosing binding keep their identity.
//
// WP-L1a.2 removes the second half of the same defect: a by-value call
// argument is a READ (the carrier has no Call host), so the caller keeps
// ownership and may still use or move its local afterwards.
// ═══════════════════════════════════════════════════════════════════════

use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::error_codes;
use shahin::lexer::Lexer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn semantic_codes(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    analyzer.analyze(&program);

    let mut flushed = CompilerSession::default();
    analyzer.flush_to_session(&mut flushed);
    flushed
        .diagnostics
        .diagnostics()
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn moved_value_codes(codes: &[String]) -> Vec<&str> {
    codes
        .iter()
        .map(String::as_str)
        .filter(|c| *c == error_codes::OWN_USE_AFTER_MOVE.as_str())
        .collect()
}

/// The callee's parameter `أ` must not inherit the moved state of the caller's
/// local `أ`. Pre-WP-L1a this program reported one `E30003` for the callee.
#[test]
fn callee_parameter_does_not_inherit_the_callers_moved_local() {
    let codes = semantic_codes(
        r#"
            دالة عرض(أ: عدد) { اطبع_عدد(أ); }
            دالة الرئيسية() {
                متغير أ = ["س"];
                متغير ب = أ;
                عرض(7);
                اطبع(ب[0]);
            }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "the callee parameter is its own binding: {codes:?}"
    );
}

/// The caller's own use-after-move must still be reported.
#[test]
fn caller_use_after_move_is_still_rejected() {
    let codes = semantic_codes(
        r#"
            دالة الرئيسية() {
                متغير أ = ["س"];
                متغير ب = أ;
                اطبع(أ[0]);
            }
        "#,
    );
    assert!(
        !moved_value_codes(&codes).is_empty(),
        "a read of the caller's moved local must stay rejected: {codes:?}"
    );
}

/// A callee that declares a name the caller has already moved must not clear
/// the caller's moved state. Pre-WP-L1a both shared one LocalId, the callee
/// re-declared it, and the caller's read below was silently accepted.
#[test]
fn callee_declaration_does_not_reset_the_callers_moved_state() {
    let codes = semantic_codes(
        r#"
            دالة ترحيب() {
                متغير ج = ["ط"];
                متغير د = ج;
            }
            دالة الرئيسية() {
                متغير ج = ["س"];
                متغير د = ج;
                ترحيب();
                اطبع(ج[0]);
            }
        "#,
    );
    assert!(
        !moved_value_codes(&codes).is_empty(),
        "the callee must not launder the caller's moved value: {codes:?}"
    );
}

/// The documented `p_param` shape: two callees whose parameters share the
/// callers' local names. Their own bodies are legal and must report nothing.
#[test]
fn indexed_parameter_bodies_report_no_moved_value_error() {
    let codes = semantic_codes(
        r#"
            هيكل شخصيه { اسم: نص }
            دالة عدل_عنصر(ن: مصفوفة<نص>) { ن[0] = "ب"; }
            دالة الرئيسية() {
                متغير ن = ["أ"];
                عدل_عنصر(ن);
            }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "the callee's use of its own parameter is not the caller's move: {codes:?}"
    );
}

// ── WP-L1a.2 — a by-value call argument is a read of caller memory ─────────
//
// `materialize_move_facts_ast` (the canonical carrier the MIR operand flip
// consumes) has three transfer hosts: Assign, StructField and Return. A Call
// argument is not one of them, so the lowered MIR passes the argument as
// `Copy`, the callee never drops the parameter and duplicates into every
// owning destination (continuation 20's ratified contract). The semantic phase
// nevertheless recorded a caller-side `move_variable` for every argument whose
// type was not Copy, so a later read of a value that was never consumed was
// rejected as `E30003`. These cells pin the two authorities together.

/// A non-Copy (struct) by-value argument leaves the caller's local owned, so
/// reading it after the call is legal. Pre-WP-L1a.2: one false `E30003`.
#[test]
fn by_value_struct_argument_does_not_move_the_caller_local() {
    let codes = semantic_codes(
        r#"
            هيكل شخصيه { اسم: نص }
            دالة ك_عن(س: شخصيه) { اطبع(س.اسم); }
            دالة الرئيسية() {
                متغير س = شخصيه { اسم: "أ" };
                ك_عن(س);
                اطبع(س.اسم);
            }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "the callee receives a read of caller memory, not a transfer: {codes:?}"
    );
}

/// Same for an array argument, and the caller may still move it afterwards:
/// the move that matters is the one with a carrier host.
#[test]
fn by_value_array_argument_leaves_a_movable_local() {
    let codes = semantic_codes(
        r#"
            دالة عرض(م: مصفوفة<نص>) { اطبع(م[0]); }
            دالة الرئيسية() {
                متغير م = ["أ"];
                عرض(م);
                متغير ن = م;
                اطبع(ن[0]);
            }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "the call is a read and the later assignment transfers: {codes:?}"
    );
}

/// The read classification must not become a launder: moving the same local
/// through an assignment after a call still rejects the later read.
#[test]
fn call_argument_does_not_suppress_a_real_assignment_move() {
    let codes = semantic_codes(
        r#"
            دالة عرض(م: مصفوفة<نص>) { اطبع(م[0]); }
            دالة الرئيسية() {
                متغير م = ["أ"];
                عرض(م);
                متغير ن = م;
                اطبع(م[0]);
            }
        "#,
    );
    assert!(
        !moved_value_codes(&codes).is_empty(),
        "a real use-after-move next to a call must stay rejected: {codes:?}"
    );
}

// ── WP-L1a.3 — methods and closures are function bodies too ───────────────
//
// WP-L1a pushed a local-id namespace for a free function body only. A struct
// method was analyzed in the enclosing namespace: an earlier method's move
// stayed visible to a later method's same-named parameter (false E30003), and a
// method body assigning from its own parameter recorded a move of caller
// memory. A closure parameter had the mirror-image defect: `get_or_create`
// reused the enclosing local's id, so declaring the parameter cleared the
// enclosing binding's moved state (false Accept). Both are the WP-L1a defect;
// these cells extend that namespace rule to every function body.

/// A method parameter is caller memory (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01), so
/// assigning from it is a duplicate, not a transfer. Pre-WP-L1a.3 the parameter
/// had no ownership entry and this body reported `E30003` on its second read.
#[test]
fn method_parameter_is_caller_memory_not_a_move() {
    let codes = semantic_codes(
        r#"
            هيكل ك {
                دالة نقل(س: نص) {
                    متغير ص = س;
                    اطبع(س);
                }
            }
            دالة الرئيسية() { }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "a method parameter is caller memory; assigning from it is not a move: {codes:?}"
    );
}

/// Two method bodies are two ownership namespaces: the first method moving its
/// local `س` must not make the second method's parameter `س` a moved value.
#[test]
fn method_parameter_does_not_inherit_a_previous_methods_moved_local() {
    let codes = semantic_codes(
        r#"
            هيكل ك {
                دالة اول() {
                    متغير س = "ن";
                    متغير ت = س;
                }
                دالة ثاني(س: نص) {
                    اطبع(س);
                }
            }
            دالة الرئيسية() { }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "each method body binds its own names: {codes:?}"
    );
}

/// A closure parameter is caller memory too.
#[test]
fn closure_parameter_is_caller_memory_not_a_move() {
    let codes = semantic_codes(
        r#"
            دالة الرئيسية() {
                متغير ع = |س| { متغير ت = س; اطبع(س); };
            }
        "#,
    );
    assert!(
        moved_value_codes(&codes).is_empty(),
        "a closure parameter is caller memory: {codes:?}"
    );
}

/// A closure parameter named like an enclosing local must bind a fresh local,
/// not clear the enclosing binding's moved state. Pre-WP-L1a.3 the final read
/// was accepted.
#[test]
fn closure_parameter_does_not_clear_the_enclosing_moved_state() {
    let codes = semantic_codes(
        r#"
            دالة الرئيسية() {
                متغير س = "ن";
                متغير ت = س;
                متغير ع = |س| { اطبع(س); };
                اطبع(س);
            }
        "#,
    );
    assert!(
        !moved_value_codes(&codes).is_empty(),
        "a closure parameter never resets the enclosing binding: {codes:?}"
    );
}

/// The same holds for a declaration inside a closure body, with no parameter
/// involved. Pre-WP-L1a.3 the body's `متغير س` re-declared the caller's local.
#[test]
fn closure_body_declaration_does_not_erase_the_enclosing_moved_state() {
    let codes = semantic_codes(
        r#"
            دالة الرئيسية() {
                متغير س = "ن";
                متغير ت = س;
                متغير ع = |مدخل| { متغير س = "م"; اطبع(مدخل); };
                اطبع(س);
            }
        "#,
    );
    assert!(
        !moved_value_codes(&codes).is_empty(),
        "a closure body's own declaration is a new binding: {codes:?}"
    );
}
