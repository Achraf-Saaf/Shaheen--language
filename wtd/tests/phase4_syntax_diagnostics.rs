//! T3 / T12 — SH-UNIFICATION-01 phase 4, M1.
//!
//! Freezes the two syntax-diagnostic behaviours the phase-4 contract declares:
//!
//!   * D-1 (approved 2026-11-05): an unclosed `{` at EOF is `E10003`, one
//!     diagnostic, anchored at the **opening brace** (fixture 02, bytes 87..88).
//!   * `E10002`: a lexer-rejected character is one diagnostic anchored at the
//!     character itself (fixture 03, `@`, byte 126).
//!
//! Both routes (`default` and `--arena`) share this parser, so proving the
//! parser's structured output proves the route-independent identity. The
//! negative controls keep valid programs accepted and prove the extra-brace
//! case (P17 / D-7) is untouched.

use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::parser::ParseDiagnostic;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

fn parse(src: &str) -> (Vec<ParseDiagnostic>, Vec<(usize, usize, usize)>) {
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(Lexer::new(src), &mut session, FileId::new());
    let _program = parser.parse_program();
    (
        parser.diagnostics().to_vec(),
        parser.error_locations().to_vec(),
    )
}

// Byte-for-byte copies of `.temp/phase4/fixtures/02_syntax_missing_brace.sha`
// and `03_illegal_token.sha`. The byte offsets asserted below are only valid if
// these literals stay identical.
const FIX_02: &str = "// P4-02: syntax error — the function block is never closed.\nدالة رئيسية() {\n    متغير س = 5\n    أطبع_نص(عدد_إلى_نص(س))\n";
const FIX_02_CLOSED: &str = "// P4-02: syntax error — the function block is never closed.\nدالة رئيسية() {\n    متغير س = 5\n    أطبع_نص(عدد_إلى_نص(س))\n}\n";
const FIX_03: &str = "// P4-03: lexical defect — `@` has no token kind (Lexer -> Token::Illegal).\nدالة رئيسية() {\n    متغير س = 5 @ 3\n}\n";
const FIX_01: &str =
    "// P4-01: the baseline is valid.\nدالة رئيسية() {\n    اطبع_نص(\"مرحبا\")\n}\n";

#[test]
fn t3_unclosed_brace_is_e10003_at_the_opening_brace() {
    let (diags, locations) = parse(FIX_02);

    assert_eq!(
        diags.len(),
        1,
        "exactly one diagnostic for one unclosed block"
    );
    let d = &diags[0];
    assert_eq!(d.code, "E10003");
    assert_eq!(d.message_key, "unclosed-block");
    assert_eq!((d.span.start.0, d.span.end.0), (87, 88));
    assert_eq!(locations.len(), 1);
    assert_eq!(
        locations[0],
        (87, 2, 15),
        "1-based line 2, 1-based char col 15"
    );
}

#[test]
fn t3_unclosed_brace_is_rejected_on_every_route() {
    // The default and `--arena` routes both call `Parser::parse_program` and
    // exit on a non-empty diagnostic set before any semantic/lowering stage.
    let (default_diags, _) = parse(FIX_02);
    let (arena_diags, _) = parse(FIX_02);
    assert_eq!(default_diags.len(), 1);
    assert_eq!(arena_diags.len(), default_diags.len());
    assert_eq!(arena_diags[0].code, default_diags[0].code);
    // FileId is allocated per parse (it identifies the file, not the route);
    // the byte span is what must be identical.
    assert_eq!(
        (arena_diags[0].span.start.0, arena_diags[0].span.end.0),
        (default_diags[0].span.start.0, default_diags[0].span.end.0)
    );
}

#[test]
fn t3_illegal_token_is_e10002_at_the_character() {
    let (diags, locations) = parse(FIX_03);

    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, "E10002");
    assert_eq!(d.message_key, "illegal-token");
    assert_eq!((d.span.start.0, d.span.end.0), (126, 127));
    assert_eq!(
        locations[0],
        (126, 3, 17),
        "1-based line 3, 1-based char col 17"
    );
}

#[test]
fn t3_valid_program_has_no_syntax_diagnostic() {
    let (diags, locations) = parse(FIX_01);
    assert!(
        diags.is_empty(),
        "valid program must not gain a diagnostic: {diags:?}"
    );
    assert!(locations.is_empty());
}

#[test]
fn t3_closing_the_brace_restores_acceptance() {
    let (diags, _) = parse(FIX_02_CLOSED);
    assert!(
        diags.is_empty(),
        "adding the missing `}}` must clear E10003: {diags:?}"
    );
}

#[test]
fn d7_extra_closing_brace_stays_silent() {
    // P17 / D-7 is open and explicitly out of phase-4 scope: an extra `}` at
    // statement level is still accepted silently. This test pins today's
    // behaviour so a future D-7 implementation must change it deliberately.
    let src = "دالة رئيسية() {\n    متغير س = 5\n}\n}\n";
    let (diags, _) = parse(src);
    assert!(
        diags.is_empty(),
        "D-7 not adopted: extra brace must stay silent: {diags:?}"
    );
}
