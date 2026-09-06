//! PARSER-DIAG-01 gates — diagnostic-only contract.
//! Reference: PLAN_PARSER_DIAG_01_TREATMENT.md (APPROVED 2026-09-06).
//! Contract = OBSERVABLE behavior; hook-site is an implementation strategy.
//!
//! Expected on BASELINE: G1 RED (4-error cascade), G2/G3 GREEN.
//! Expected after implementation: all GREEN.

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_arena::Node;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{Arena, InternPool, NodeId, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

const CANON: &str = "الفهرسة تقبل تعبيرًا واحدًا فقط";

fn parse_errors(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let _program = parser.parse_program();
    parser.errors().to_vec()
}

struct Analyzed {
    arena: Arena<Node>,
    root: NodeId,
    sema: SemanticArena,
}

fn analyze(source: &str) -> Analyzed {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "valid surface must parse clean, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    Analyzed { arena, root, sema }
}

fn lower(a: &Analyzed) -> (Vec<String>, Vec<String>) {
    let mut a2m = ArenaToMir::new(&a.sema);
    let (fns, errors) = a2m.generate_mir(&a.arena, &a.sema, a.root);
    let names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    (names, errors)
}

const GENERIC_BODY_INVALID: &str = r#"
    هيكل علبه<ت> {
        القيمه: ت
        داله ثاني(ذات) -> عدد {
            متغير م = مصفوفة [1, 2, 3]
            ارجع م[1]
        }
    }
    داله main() -> عدد {
        متغير ا = علبه<عدد> { القيمه: 5 }
        متغير ن = ا.ثاني()
        ارجع ن
    }
"#;

const GENERIC_BODY_VALID: &str = r#"
    هيكل علبه<ت> {
        القيمه: ت
        داله ثاني(ذات) -> عدد {
            متغير م = [1, 2, 3]
            ارجع م[1]
        }
    }
    داله main() -> عدد {
        متغير ا = علبه<عدد> { القيمه: 5 }
        متغير ن = ا.ثاني()
        ارجع ن
    }
"#;

// ─────────────────────────────────────────────────────────────────────────────
// G1 — Diagnostic cardinality: invalid index-comma → exactly ONE canonical
// diagnostic, zero follow-up cascade, in both top-level and generic-body contexts.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g1_invalid_comma_top_level_one_diagnostic() {
    let src = r#"
        داله main() -> عدد {
            متغير م = مصفوفة [1, 2, 3]
            ارجع 0
        }
    "#;
    let errs = parse_errors(src);
    assert_eq!(
        errs.len(),
        1,
        "exactly ONE diagnostic, got {}: {:?}",
        errs.len(),
        errs
    );
    assert!(errs[0].contains(CANON), "canonical message, got {:?}", errs[0]);
}

#[test]
fn g1_invalid_comma_generic_body_one_diagnostic() {
    let errs = parse_errors(GENERIC_BODY_INVALID);
    assert_eq!(
        errs.len(),
        1,
        "exactly ONE diagnostic, got {}: {:?}",
        errs.len(),
        errs
    );
    assert!(errs[0].contains(CANON), "canonical message, got {:?}", errs[0]);
}

// ─────────────────────────────────────────────────────────────────────────────
// G2 — Regression: the valid literal `[1, 2, 3]` inside the SAME generic body
// stays clean (parse + analyze + lower) and keeps canonical instance identity.
// The canonical fragment must NOT "leak" onto the valid path.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g2_valid_literal_inside_generic_body_untouched() {
    let errs = parse_errors(GENERIC_BODY_VALID);
    assert!(errs.is_empty(), "valid literal must parse clean, got {errs:?}");

    let a = analyze(GENERIC_BODY_VALID);
    let (names, lerr) = lower(&a);
    assert!(lerr.is_empty(), "must lower clean, got {lerr:?}");
    assert!(
        names.iter().any(|n| n.contains("علبه#ثاني")),
        "canonical instance, got {names:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G3 — No unnecessary cascade / comma-in-brackets boundaries.
// Parse-level: zero errors, so the canonical fragment cannot appear either.
// NOTE: slice forms `[0:]`/`[1:3]` are EXCLUDED — they have a pre-existing,
// separate parse gap on baseline (PLAN §5a), out of this diagnostic-only scope.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g3a_single_index_single_and_empty_literal_surfaces() {
    let src = r#"
        داله main() -> عدد {
            متغير قيم = [10, 20, 30]
            متغير ا = قيم[0]
            متغير د = [5]
            متغير ه = []
            ارجع ا
        }
    "#;
    let errs = parse_errors(src);
    assert!(
        errs.is_empty(),
        "single-index/single/empty surfaces must parse clean, got {errs:?}"
    );
}

#[test]
fn g3b_type_annotation_comma_keeps_own_path() {
    let src = r#"
        داله main() -> عدد {
            متغير م: مصفوفة[عدد, 100]
            ارجع 0
        }
    "#;
    let errs = parse_errors(src);
    assert!(
        errs.is_empty(),
        "type-annotation comma must keep its own path, got {errs:?}"
    );
}

#[test]
fn g3c_expression_start_array_literal_survives() {
    let src = r#"
        داله main() -> عدد {
            متغير م = [1, 2, 3]
            ارجع م[1]
        }
    "#;
    let errs = parse_errors(src);
    assert!(
        errs.is_empty(),
        "expression-start array literal must survive, got {errs:?}"
    );
}