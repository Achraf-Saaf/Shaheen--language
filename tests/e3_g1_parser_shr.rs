//! G1 / F02-1 — `>>` nested-generic parser fix: regression + adversarial gate.
//!
//! Locks the F02-1 contract (director-approved, parser-only, no semantics):
//!   1. nested generic parses correctly (`خيار<خيار<عدد>>` annotation intact)
//!   2. `>>` closes two generic levels
//!   3. no statement loss
//!   4. no AST truncation (initializer survives)
//!   5. legacy/shift operators unaffected (`<<` / `>>` expressions still parse)
//!   6. unterminated generic annotations emit a diagnostic (no silent swallow)

use shahin::ast::{Statement, VarStatement};
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

struct Parsed {
    session: CompilerSession,
    program: shahin::ast::Program,
    normalized_count: usize,
    parser_errors: usize,
}

fn parse(src: &str) -> Parsed {
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(Lexer::new(src), &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors = parser.errors().len();
    let normalized_count = normalize_program(&program).statements.len();
    Parsed {
        session,
        program,
        normalized_count,
        parser_errors,
    }
}

fn var_decls(program: &shahin::ast::Program) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for s in &program.statements {
        if let Some(v) = s.as_any().downcast_ref::<VarStatement>() {
            out.push((
                v.name.value.clone(),
                v.var_type
                    .as_ref()
                    .map(|t| t.value.clone())
                    .unwrap_or_default(),
                v.value.is_some(),
            ));
        }
    }
    out
}

// ────────────────────────────────────────────────────────────────────
// 1+2. Nested generics parse; `>>` closes two generic levels.
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_nested_optional_parses_without_loss() {
    let src = "متغير م: خيار<خيار<عدد>> = بعض(1); متغير ص: عدد = 99";
    let p = parse(src);
    let decls = var_decls(&p.program);
    assert_eq!(decls.len(), 2, "second statement must NOT be swallowed");
    assert_eq!(decls[0].0, "م", "first var name");
    assert_eq!(
        decls[0].1, "خيار<خيار<عدد>>",
        "nested annotation must be intact"
    );
    assert!(decls[0].2, "initializer must survive (no AST truncation)");
    assert_eq!(decls[1].0, "ص", "second var preserved");
    assert_eq!(decls[1].1, "عدد");
    assert!(decls[1].2, "second var initializer preserved");
    assert!(
        p.normalized_count >= 2,
        "normalized statement count must not collapse"
    );
}

#[test]
fn g1_nested_array_parses_without_loss() {
    let src = "متغير أ: مصفوفة<مصفوفة<عدد>> = [1]";
    let p = parse(src);
    let decls = var_decls(&p.program);
    assert_eq!(decls.len(), 1);
    // Base and inner generic tokens are both lexer-folded (ة→ه); the capture is
    // verified by structure (balanced `>>` close, no swallow) rather than spelling.
    assert!(decls[0].1.starts_with("مصفوف"), "got: {}", decls[0].1);
    assert!(decls[0].1.ends_with("<عدد>>"), "got: {}", decls[0].1);
    assert_eq!(
        decls[0].1.matches('>').count(),
        2,
        "two closers, one level pair each"
    );
    assert!(decls[0].2, "array initializer preserved");
}

// ────────────────────────────────────────────────────────────────────
// Adversarial nesting depths (>>> and spaced closers).
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_nested_depth3_and4_parse() {
    let depth3 = "متغير أ: خيار<خيار<خيار<عدد>>> = بعض(1)";
    let dp3 = parse(depth3);
    let d3 = var_decls(&dp3.program);
    assert_eq!(d3.len(), 1);
    assert_eq!(
        d3[0].1, "خيار<خيار<خيار<عدد>>>",
        "3-level annotation intact"
    );
    assert!(d3[0].2);

    let depth4 = "متغير أ: خيار<خيار<خيار<خيار<عدد>>>> = بعض(1); متغير ت: نص = \"x\"";
    let dp4 = parse(depth4);
    let d4 = var_decls(&dp4.program);
    assert_eq!(
        d4.len(),
        2,
        "following statement must survive 4-level nesting"
    );
    assert_eq!(
        d4[0].1, "خيار<خيار<خيار<خيار<عدد>>>>",
        "4-level annotation intact"
    );

    // spaced closers `> >` must still close cleanly (pre-existing valid form)
    let spaced = "متغير أ: خيار<خيار<عدد> > = بعض(1)";
    let sp = parse(spaced);
    let ds = var_decls(&sp.program);
    assert_eq!(
        ds[0].1, "خيار<خيار<عدد>>",
        "spaced closers normalize to nested annotation"
    );
}

// ────────────────────────────────────────────────────────────────────
// 3+4. No statement loss / no truncation: initializer + raw-value sanity.
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_trailing_statements_survive() {
    let src = "متغير أ: خيار<خيار<عدد>> = بعض(1); دالة ف() -> عدد { ارجع 5 } متغير ب = 3;";
    let p = parse(src);
    let decls = var_decls(&p.program);
    assert_eq!(
        decls.len(),
        2,
        "var decls after the nested annotation must survive"
    );
    assert_eq!(p.program.statements.len(), 3, "fn stmt must survive");
}

// ────────────────────────────────────────────────────────────────────
// 5. Shift operators unaffected (lexer Shr/Shl still expressions).
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_shift_expressions_unchanged() {
    for src in [
        "متغير د = 1 << 2",
        "متغير ص = 8 >> 2",
        "دالة م() -> عدد { متغير س = 5; ارجع س << 1 }",
    ] {
        let p = parse(src);
        assert_eq!(p.program.statements.len(), 1, "shift stmt parses: {src}");
        let c = shahin::check(src);
        assert!(c.is_ok(), "shift program type-checks: {src} → {c:?}");
    }
    // `>>` as pure expression token must NOT be consumed by type-name logic
    let src = "متغير د = 1 >> 2";
    let d = var_decls(&parse(src).program);
    assert!(d[0].2, ">> expression initializer preserved");
}

// ────────────────────────────────────────────────────────────────────
// 5b. Bracket const-expr `>>` stays TEXT inside `[...]` (array sugar).
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_bracket_form_keeps_shift_text() {
    // `مصفوفة[عدد، 1>>2]` — bracket content is raw-text captured verbatim; the
    // token stream normalizes the Arabic comma to ASCII `,`. `>>` must survive
    // as TEXT here (it is NOT a generic closer inside `[...]`), so the capture
    // keeps the full shift expression.
    let src = "متغير أ: مصفوفة[عدد، 1>>2] = [1]";
    let p = parse(src);
    let d = var_decls(&p.program);
    assert!(d[0].1.starts_with("مصفوف"), "got: {}", d[0].1);
    assert!(
        d[0].1.ends_with("<عدد, 1>>2>"),
        ">> must stay text in bracket form: got: {}",
        d[0].1
    );
    assert!(d[0].2, "bracket-form initializer preserved");
}

// ────────────────────────────────────────────────────────────────────
// 6. Unterminated generic annotations now report instead of silently
//    swallowing to EOF (no silent truncation).
// ────────────────────────────────────────────────────────────────────

#[test]
fn g1_unterminated_annotation_reports_error() {
    let src = "متغير أ: خيار<عدد";
    let p = parse(src);
    assert!(
        p.parser_errors > 0,
        "unterminated annotation must push a parse error (no silent acceptance)"
    );
}

#[test]
fn g1_unterminated_nested_reports_error() {
    let src = "متغير أ: خيار<خيار<عدد";
    let p = parse(src);
    assert!(p.parser_errors > 0, "unterminated nested annotation errors");
}
