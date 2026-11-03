//! UNKNOWN-CONCAT-01 — Oracle Probe (investigation only, no fix, no policy change).
//!
//! Runs each corpus source through BOTH the legacy `SemanticAnalyzer` (the
//! E0.3.6 oracle) and the `SemanticArena` (current authority), recording
//! acceptance. The point is to ESTABLISH the intended legacy behavior for
//! mixed-concat typing (`عدد + "نص"` -> Unknown -> forged LEFT type @
//! semantic_arena.rs:4532) before any F1-F5 decision. See
//! `docs/compiler/unknown-concat-01-investigation.md`.
//!
//! No hard assertions: parse/type verdicts are recorded and printed. The test
//! stays green and serves as a documented evidence snapshot.

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Probe {
    name: &'static str,
    src: &'static str,
    note: &'static str,
}

/// Differential verdict: errors reported by legacy vs by arena (semantic phase).
fn verdict(src: &str) -> (Vec<String>, Vec<String>) {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();

    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalize_program(&program));
    let legacy_errors: Vec<String> = legacy.errors();

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena_nodes, root_node_id) =
        convert_program(&normalize_program(&program), &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena_nodes, root_node_id);
    let arena_errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

    (legacy_errors, arena_errors)
}

/// P1/P3 — mixed-concat operand pairs (order symmetry).
const P1_P3_MIXED_PAIRS: &[Probe] = &[
    Probe {
        name: "p1a_mixed_assign_num_left",
        src: "دالة main() -> عدد { متغير س = 0; س = س + \"نص\"; ارجع 0 }",
        note: "P1: عدد + نص assigned to عدد var — the c8_16 shape",
    },
    Probe {
        name: "p1b_mixed_assign_num_right",
        src: "دالة main() -> عدد { متغير س = 0; س = \"نص\" + س; ارجع 0 }",
        note: "P3: نص + عدد (left swapped) — order-dependence fingerprint",
    },
    Probe {
        name: "p1c_str_left_then_num_op",
        src: "دالة main() -> عدد { متغير س = 0; متغير ع = \"نص\" + س; ارجع 0 }",
        note: "P1: mixed concat feeding an untyped declaration",
    },
    Probe {
        name: "p3a_strlit_concat_strlit",
        src: "دالة main() -> عدد { متغير أ = \"نص\"; متغير ب = \"سطر\"; أ = أ + ب; ارجع 0 }",
        note: "P4 sanity: pure Str + Str concat must stay valid in both",
    },
    Probe {
        name: "p3b_strlit_concat_in_decl",
        src: "دالة main() -> عدد { متغير ج = \"نص\" + \"سطر\"; ارجع 0 }",
        note: "P4 sanity: concat in untyped declaration",
    },
];

/// P2 — target contexts for the SAME mixed concat `س + "نص"`.
const P2_TARGET_CONTEXTS: &[Probe] = &[
    Probe {
        name: "p2a_decl_untyped_target",
        src: "دالة main() -> عدد { متغير س = 0; متغير ع = س + \"نص\"; ارجع 0 }",
        note: "P2: declaration (untyped target)",
    },
    Probe {
        name: "p2b_return_num_target",
        src: "دالة main() -> عدد { متغير س = 0; ارجع س + \"نص\" }",
        note: "P2: return into declared عدد return type",
    },
    Probe {
        name: "p2c_arg_typed_param",
        src: "دالة خذ(ن: عدد) -> عدد { ارجع ن } دالة main() -> عدد { متغير س = 0; خذ(س + \"نص\"); ارجع 0 }",
        note: "P2: argument against typed-count param",
    },
    Probe {
        name: "p2d_condition_guard",
        src: "دالة main() -> عدد { متغير س = 0; اذا (س + \"نص\") { } ارجع 0 }",
        note: "P2: condition guard (boolean-typed position)",
    },
    Probe {
        name: "p2e_bare_expression_statement",
        src: "دالة main() -> عدد { متغير س = 0; س + \"نص\"; ارجع 0 }",
        note: "P2: expression statement (result discarded)",
    },
];

/// P5 — separation: `=` as an expression value (its own Unknown channel,
/// semantic_arena.rs:3075 default), independent of mixed `+`.
const P5_ASSIGN_EXPR: &[Probe] = &[
    Probe {
        name: "p5a_assign_expr_in_typed_decl",
        src: "دالة main() -> عدد { متغير س = 5; متغير ص = 5; متغير ع: عدد = (ص = س); ارجع 0 }",
        note: "P5: `=`-as-expression value, typed عدد target — isolates the `=` → Unknown channel",
    },
    Probe {
        name: "p5b_assign_expr_in_untyped_decl",
        src: "دالة main() -> عدد { متغير س = 5; متغير ص = 5; متغير ع = (ص = س); ارجع 0 }",
        note: "P5: same but untyped declaration target",
    },
];

#[test]
fn unknown_concat_oracle_probe() {
    let mut total = 0;
    eprintln!("===== UNKNOWN-CONCAT-01 ORACLE PROBE (legacy vs arena, semantic phase) =====");
    for group in [P1_P3_MIXED_PAIRS, P2_TARGET_CONTEXTS, P5_ASSIGN_EXPR] {
        for p in group {
            total += 1;
            let (legacy_errs, arena_errs) = verdict(p.src);
            let legacy_ok = legacy_errs.is_empty();
            let arena_ok = arena_errs.is_empty();
            let legacy_label = if legacy_ok {
                "ACCEPT".to_string()
            } else {
                format!("REJECT({})", legacy_errs.len())
            };
            let arena_label = if arena_ok {
                "ACCEPT".to_string()
            } else {
                format!("REJECT({})", arena_errs.len())
            };
            eprintln!(
                "  {} | legacy={} arena={} | {}",
                p.name, legacy_label, arena_label, p.note
            );
            if !legacy_ok {
                for e in legacy_errs.iter().take(2) {
                    eprintln!("       legacy: {}", e);
                }
            }
            if !arena_ok {
                for e in arena_errs.iter().take(2) {
                    eprintln!("       arena:  {}", e);
                }
            }
        }
    }
    eprintln!(
        "===== ORACLE PROBE: {} probes recorded (evidence snapshot, no verdict asserted) =====",
        total
    );
}
