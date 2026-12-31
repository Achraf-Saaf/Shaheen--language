//! Adversarial probes for Arabic normalization — spoofing surfaces & fail-safe
//! behaviour.
//!
//! These tests deliberately attack the *boundaries* of the fold contract:
//!   1. Does keyword reservation survive every fold-variant spelling, and is
//!      the parse verdict spelling-invariant (canonical vs folded)?  Note the
//!      parser intentionally re-permits keyword *tokens* as identifier names
//!      in name positions (parser.rs:2133-2163), so "rejection" is not the
//!      contract; *consistency across spellings* is.
//!   2. Do the two normalizers (lexer `ة→ه`, trait `ه→ة`) converge or diverge?
//!   3. Does the differential-lexer audit degrade fail-safe (not fail-open)?
//!
//! Nothing here is an expected-bug assertion except where explicitly labelled
//! "PINNED LIMITATION" — those pin CURRENT behaviour so a future change shows
//! up as a visible test diff (repo convention, see e1_inst_and_unicode.rs).

use shahin::differential_lexer::DifferentialLexer;
use shahin::lexer::Lexer;
use shahin::trait_checker::normalize_arabic_name;

fn lex_one(src: &str) -> shahin::token::Token {
    Lexer::new(src).next_token()
}

fn lex_ident_text(src: &str) -> String {
    match lex_one(src) {
        shahin::token::Token::Identifier(s) => s,
        other => panic!("expected identifier for {:?}, got {:?}", src, other),
    }
}

// =====================================================================
// 1. Keyword-reservation escape via harakat (spoofing surface)
// =====================================================================

#[test]
fn harakat_variant_of_keyword_becomes_an_identifier() {
    // `داله` (no diacritic) is the reserved keyword Function.
    assert_eq!(lex_one("داله"), shahin::token::Token::Function);

    // `دَالَه` = د ا ل + fatha (U+064E) + ه. read_identifier KEEPS harakat,
    // so the folded text is `دالَه`, which is NOT in the keyword table.
    // => a diacritic-carrying spelling sidesteps keyword reservation and
    //    lexes as a plain identifier. PINNED: visually near-identical text,
    //    semantically different token class.
    let with_haraka = "\u{062F}\u{0627}\u{0644}\u{064E}\u{0647}";
    match lex_one(with_haraka) {
        shahin::token::Token::Identifier(s) => {
            assert_ne!(s, "داله", "haraka must survive and defeat keyword lookup");
            assert!(s.chars().any(|c| ('\u{064B}'..='\u{065F}').contains(&c)));
        }
        other => panic!(
            "expected identifier (haraka defeats keyword table), got {:?}",
            other
        ),
    }
}

#[test]
fn every_keyword_spelling_variant_is_reserved() {
    // No spelling variant of a keyword may escape: all fold to the reserved form.
    for spelling in ["دالة", "داله", "وظيفة", "وظيفه", "وظايف", "عمل"] {
        assert_eq!(
            lex_one(spelling),
            shahin::token::Token::Function,
            "{:?} must be reserved as Function",
            spelling
        );
    }
    for spelling in ["اذا", "إذا"] {
        assert_eq!(lex_one(spelling), shahin::token::Token::If);
    }
}

#[test]
fn keyword_word_as_variable_name_is_spelling_invariant() {
    // FINDING (documented behaviour, not a bug): the lexer reserves every
    // fold-variant of a keyword to the same Token, but the PARSER then
    // deliberately re-permits keyword tokens as identifiers in name positions
    // (`identifier_value_from_token`, parser.rs ~2142-2163 — its doc comment
    // states "Shahin permits keyword-words as identifiers in specific
    // positions"). So a keyword spelling is NOT rejected as a variable name.
    // The security-relevant property to pin is therefore *consistency*: the
    // parse verdict must not depend on which spelling variant was written.
    fn err_count(src: &str) -> usize {
        let lexer = Lexer::new(src);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let file_id = shahin::source_manager::FileId::new();
        let mut parser = shahin::parser::Parser::new(lexer, &mut session, file_id);
        let _ = parser.parse_program();
        parser.errors().len()
    }
    for (canonical, variant) in [
        ("متغير دالة = 5", "متغير داله = 5"), // Function: ة vs ه
        ("متغير اذا = 5", "متغير إذا = 5"),   // If: plain alef vs hamza-alef
    ] {
        assert_eq!(
            err_count(canonical),
            err_count(variant),
            "spelling variant must not change the parse verdict: {:?} vs {:?}",
            canonical,
            variant
        );
    }
}

// =====================================================================
// 2. The two normalizers — convergence, direction, idempotence
// =====================================================================

#[test]
fn lexer_and_trait_normalizers_converge_on_taa_marbuta() {
    // Lexer folds ة→ه; trait normalizer folds ه→ة. Composed, both source
    // spellings of the SAME name must reach the SAME canonical text.
    let from_taa = lex_ident_text("مكتبة"); // -> مكتبه
    let from_haa = lex_ident_text("مكتبه"); // -> مكتبه
    assert_eq!(from_taa, from_haa);
    assert_eq!(
        normalize_arabic_name(&from_taa),
        normalize_arabic_name(&from_haa)
    );
    assert_eq!(normalize_arabic_name(&from_taa), "مكتبة");
}

#[test]
fn trait_normalizer_is_idempotent_and_one_directional() {
    // Only ه→ة is rewritten; a second pass is a no-op.
    assert_eq!(normalize_arabic_name("مكتبه"), "مكتبة");
    assert_eq!(normalize_arabic_name("مكتبة"), "مكتبة");
    assert_eq!(
        normalize_arabic_name(&normalize_arabic_name("مكتبه")),
        "مكتبة"
    );
    // It must NOT touch hamza-alef / alef-maqsura (those are the lexer's job).
    assert_eq!(normalize_arabic_name("احمد"), "احمد");
    assert_eq!(normalize_arabic_name("مصطفي"), "مصطفي");
}

// =====================================================================
// 3. Differential lexer — fail-safe degradation + pinned span stub
// =====================================================================

#[test]
fn compare_without_baseline_is_fail_safe() {
    let dl = DifferentialLexer::new();
    let snapshot = dl.capture_snapshot("متغير س = 5");
    let result = dl.compare("never-baselined.sh", &snapshot);
    assert!(
        !result.identical,
        "missing baseline must not be reported identical"
    );
    assert!(
        result.summary.regression_detected,
        "missing baseline must fail SAFE (regression flagged), not fail open"
    );
}

#[test]
fn snapshot_spans_are_currently_stubbed() {
    // PINNED LIMITATION: DifferentialLexer::extract_span returns default zeros
    // (differential_lexer.rs placeholder), so every snapshot token reports
    // span (0,0,0,0,0,0) regardless of its real position. This test fails
    // loudly the moment real span extraction is enabled — a deliberate
    // behaviour-change tripwire, not an endorsement of the stub.
    let dl = DifferentialLexer::new();
    let snapshot = dl.capture_snapshot("متغير اسم = 42 + texto");
    assert!(!snapshot.tokens.is_empty(), "lexer must produce tokens");
    for tok in &snapshot.tokens {
        assert_eq!(
            tok.start_byte, 0,
            "span stub: start_byte pinned at 0 for {:?}",
            tok.token_kind
        );
        assert_eq!(tok.end_byte, 0, "span stub: end_byte pinned at 0");
        assert_eq!(tok.line, 0, "span stub: line pinned at 0");
        assert_eq!(tok.column, 0, "span stub: column pinned at 0");
        assert_eq!(tok.utf16_offset, 0, "span stub: utf16_offset pinned at 0");
    }
}

#[test]
fn snapshot_normalized_lexeme_matches_lexer_fold_direction() {
    // `normalized_lexeme` uses differential_lexer::normalize_arabic which folds
    // ة→ه — the SAME direction as the lexer. An identifier spelled with ة must
    // therefore already be ه by the time it is snapshotted.
    let dl = DifferentialLexer::new();
    let snapshot = dl.capture_snapshot("مكتبة");
    let ident = snapshot
        .tokens
        .iter()
        .find(|t| t.token_kind.contains("Identifier"));
    let ident = ident.expect("expected an identifier token");
    assert!(
        !ident.normalized_lexeme.contains('\u{0629}'),
        "ة must be folded away"
    );
    assert_eq!(ident.normalized_lexeme, "مكتبه");
}
