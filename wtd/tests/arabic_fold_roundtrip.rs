//! Arabic identifier folding — round-trip & equivalence robustness tests.
//!
//! Pins the lexer fold contract at its single point (`Lexer::normalize_char`):
//!   أ/إ/آ → ا,   ة → ه,   ى → ي   (harakat are preserved, NOT folded)
//!
//! The fold happens inside `read_identifier`, BEFORE the keyword-table lookup,
//! so a folded identifier can never "escape" a reserved keyword. These tests
//! pin that behaviour and prove that every spelling variant of the same name
//! reaches ONE symbol identity through the full arena → MIR pipeline.

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast::FunctionStatement;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::token::Token;

// ---------------------------------------------------------------------
// Public-API pipeline harness (mirrors e1_inst_and_unicode.rs).
// ---------------------------------------------------------------------

fn lex_one(src: &str) -> Token {
    Lexer::new(src).next_token()
}

fn parse(src: &str) -> shahin::ast::Program {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );
    program
}

fn analyze(
    src: &str,
) -> (
    shahin::intern::Arena<shahin::ast_arena::Node>,
    shahin::intern::NodeId,
    InternPool,
) {
    let program = parse(src);
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    (arena, root, pool)
}

fn to_mir(src: &str) -> Vec<shahin::mir::MirFunction> {
    let (arena, root, pool) = analyze(src);
    let mut semantic = SemanticArena::new();
    semantic.set_pool(pool);
    semantic.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&semantic);
    let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
    assert!(errors.is_empty(), "MIR errors: {:?}", errors);
    fns
}

fn mir_function_names(src: &str) -> Vec<String> {
    let mut names: Vec<String> = to_mir(src).iter().filter_map(|f| f.name.clone()).collect();
    names.sort();
    names
}

fn first_function(program: &shahin::ast::Program) -> &FunctionStatement {
    for stmt in &program.statements {
        if let Some(f) = stmt.as_any().downcast_ref::<FunctionStatement>() {
            return f;
        }
    }
    panic!("no top-level FunctionStatement");
}

// =====================================================================
// SECTION A — fold contract at the single lexer point
// =====================================================================

#[test]
fn fold_taa_marbuta_to_haa() {
    // ة (U+0629) folds to ه (U+0647).
    assert_eq!(lex_one("مكتبة"), Token::Identifier("مكتبه".to_string()));
    // Idempotent: already-canonical text passes through unchanged.
    assert_eq!(lex_one("مكتبه"), Token::Identifier("مكتبه".to_string()));
}

#[test]
fn fold_hamza_forms_to_plain_alef() {
    // أ/إ/آ all collapse to ا (U+0627): three spellings, ONE identity.
    assert_eq!(lex_one("أحمد"), Token::Identifier("احمد".to_string()));
    assert_eq!(lex_one("إحمد"), Token::Identifier("احمد".to_string()));
    assert_eq!(lex_one("آحمد"), Token::Identifier("احمد".to_string()));
    assert_eq!(lex_one("احمد"), Token::Identifier("احمد".to_string()));
}

#[test]
fn fold_alef_maqsura_to_yaa() {
    // ى (U+0649) folds to ي (U+064A).
    assert_eq!(lex_one("مصطفى"), Token::Identifier("مصطفي".to_string()));
    assert_eq!(lex_one("مصطفي"), Token::Identifier("مصطفي".to_string()));
}

#[test]
fn keyword_recognition_happens_after_folding() {
    // The whole point: folded text is what the keyword table is consulted with.
    assert_eq!(lex_one("دالة"), Token::Function); // ة spelling
    assert_eq!(lex_one("داله"), Token::Function); // ه spelling (folded form)
    assert_eq!(lex_one("وظيفة"), Token::Function);
    assert_eq!(lex_one("وظيفه"), Token::Function);
    assert_eq!(lex_one("إذا"), Token::If);
    assert_eq!(lex_one("اذا"), Token::If);
}

// =====================================================================
// SECTION B — variant spellings collapse to ONE symbol identity
// =====================================================================

#[test]
fn variant_identifiers_intern_to_one_symbol_id() {
    // lex → intern: distinct source spellings must produce the SAME SymbolId.
    // This is the intended collision (documented surface, not a bug).
    let mut pool = InternPool::new();
    let a = match lex_one("أحمد") {
        Token::Identifier(s) => pool.intern(&s),
        other => panic!("expected identifier, got {:?}", other),
    };
    let b = match lex_one("إحمد") {
        Token::Identifier(s) => pool.intern(&s),
        other => panic!("expected identifier, got {:?}", other),
    };
    let c = match lex_one("احمد") {
        Token::Identifier(s) => pool.intern(&s),
        other => panic!("expected identifier, got {:?}", other),
    };
    assert_eq!(a, b);
    assert_eq!(b, c);
    assert_eq!(pool.len(), 1, "three spellings must intern to one symbol");
}

#[test]
fn variant_function_declaration_uses_folded_name() {
    let program = parse("دالة مكتبة(س: عدد) -> عدد { رجع س }");
    let f = first_function(&program);
    assert_eq!(
        f.name.value, "مكتبه",
        "declaration name must be the folded form"
    );
    assert!(
        !f.name.value.contains('\u{0629}'),
        "no raw ة may survive into the AST"
    );
}

#[test]
fn variant_spelling_is_pipeline_equivalent_to_canonical() {
    // Canonical spelling (all ه) vs variant spelling (ة) of the SAME name must
    // produce identical MIR function identities.
    let canonical = "دالة مكتبه(س: عدد) -> عدد { رجع س }";
    let variant = "دالة مكتبة(س: عدد) -> عدد { رجع س }";
    assert_eq!(
        mir_function_names(canonical),
        mir_function_names(variant),
        "spelling variants must not diverge through the pipeline"
    );
}

#[test]
fn declaration_and_reference_with_different_spellings_still_resolve() {
    // Declared with ة, called with ه — must resolve to the same function and
    // not produce an undefined-name / unresolved MIR error.
    let src = "دالة مكتبة(س: عدد) -> عدد { رجع س } دالة الربط() -> عدد { مكتبه(5) }";
    let names = mir_function_names(src);
    // AO-ARENA-FN-NAME-UNSANITIZED-01 (#18): the folded callee is emitted under
    // its sanitized symbol — the lexer folds ة→ه, then lower_function sanitizes
    // — equal to the call-site symbol. Resolution itself is proven by to_mir's
    // errors.is_empty() and the spelling-equivalence test above; this asserts
    // the folded callee exists under the corrected (sanitized) contract.
    let folded = shahin::name_sanitizer::NameSanitizer::sanitize("مكتبه");
    assert!(
        names.iter().any(|n| n == &folded),
        "folded callee must exist under its sanitized symbol: {:?}",
        names
    );
}

// =====================================================================
// SECTION C — the fold must not erase information it never owned
// =====================================================================

#[test]
fn fold_preserves_harakat() {
    // The contract folds letter variants only. Harakat are part of the
    // identifier's spelling and must survive untouched (the lexer explicitly
    // keeps them instead of treating them as whitespace).
    let spelled = "مُحَمَّد";
    assert_eq!(
        lex_one(spelled),
        Token::Identifier(spelled.to_string()),
        "harakat must not be folded or dropped inside an identifier"
    );
}

#[test]
fn arabic_indic_digits_fold_to_ascii_inside_identifiers() {
    // `نتيجة٢٣` and `نتيجة23` are the same identifier: Arabic-Indic digits are
    // normalized to their ASCII form in identifier continuation, mirroring
    // `read_number`. This is the digit half of the same single fold point.
    assert_eq!(
        lex_one("نتيجة٢٣"),
        Token::Identifier("نتيجه23".to_string())
    );
    assert_eq!(
        lex_one("نتيجة23"),
        Token::Identifier("نتيجه23".to_string())
    );
}
