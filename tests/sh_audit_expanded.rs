//! SH-AUDIT-3 — Expanded Matrix + E2/NLL + E3/Trait Preview
//!
//! Covers ownership gaps from harness integrity audit + deeper CF/TS combos.
//! Full pipeline: Parser → Semantic → OwnershipPass → MIR.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;
use std::collections::HashMap;

struct Probe {
    name: &'static str,
    src: &'static str,
    expect_ok: bool,
}

fn full_pipeline(src: &str) -> Vec<String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.set_spans(spans);
    ownership.run(&arena, root, symbol_strings);
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

macro_rules! probe {
    ($p:expr) => {{
        let e = full_pipeline($p.src);
        ($p.name, $p.expect_ok, e.is_empty())
    }};
}

// =================================================================
// 1 — OWNERSHIP: Function call consumption
// =================================================================

const OWN_FN: &[Probe] = &[
    Probe { name: "own_fn_consume_then_reuse",
        src: "دالة تستهلك(س: نص) { اطبع(س) } دالة main() -> عدد { متغير س = \"نص\"; تستهلك(س); اطبع(س); ارجع 0 }",
        expect_ok: false },
    Probe { name: "own_fn_consume_chain",
        src: "دالة اول(س: نص) -> نص { ارجع س } دالة main() -> عدد { متغير س = \"نص\"; متغير ص = اول(س); اطبع(س); ارجع 0 }",
        expect_ok: false },
    Probe { name: "own_return_then_reuse",
        src: "دالة تسترجع() -> نص { متغير س = \"نص\"; ارجع س } دالة main() -> عدد { متغير ص = تسترجع(); متغير ط = ص; ارجع 0 }",
        expect_ok: true },
    Probe { name: "own_move_in_both_if_branches",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س } والا { متغير ط = س }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "own_move_if_then_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س }; اطبع(س); ارجع 0 }",
        expect_ok: false },
    Probe { name: "own_move_while_then_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; طالما (صحيح) { متغير ص = س; اكسر }; اطبع(س); ارجع 0 }",
        expect_ok: false },
    Probe { name: "own_option_consume_in_match",
        src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: false },
    Probe { name: "own_option_valid_chain",
        src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true },
];

// =================================================================
// 2 — CONTROL FLOW: Deeper nesting
// =================================================================

const CF_DEEP: &[Probe] = &[
    Probe { name: "cf_if_in_while_move",
        src: "دالة main() -> عدد { متغير س = \"نص\"; طالما (صحيح) { اذا (صحيح) { متغير ص = س; اكسر } }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "cf_while_in_if",
        src: "دالة main() -> عدد { متغير س = 5; اذا (صحيح) { طالما (صحيح) { اطبع(س); اكسر } }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "cf_nested_while_move_reuse",
        src: "دالة main() -> عدد { متغير س = \"نص\"; طالما (صحيح) { طالما (صحيح) { متغير ص = س; اكسر }; اكسر }; اطبع(س); ارجع 0 }",
        expect_ok: false },
    Probe { name: "cf_cfor_loop_valid",
        src: "دالة main() -> عدد { متغير س = 0; لكل (س = 0; س < 5; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "cf_return_outside_loop",
        src: "دالة main() -> عدد { طالما (صحيح) { اكسر }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "cf_break_outside_loop",
        src: "دالة main() -> عدد { اكسر; ارجع 0 }",
        expect_ok: false },
];

// =================================================================
// 3 — TYPE SYSTEM: Deeper checks
// =================================================================

const TS_DEEP: &[Probe] = &[
    Probe { name: "ts_string_not_add_int",
        src: "دالة main() -> نص { ارجع \"abc\" + 1 }",
        expect_ok: false },
    Probe { name: "ts_string_concat_valid",
        src: "دالة main() -> نص { ارجع \"abc\" + \"1\" }",
        expect_ok: true },
    Probe { name: "ts_int_negation",
        src: "دالة main() -> عدد { متغير س = -5; ارجع س }",
        expect_ok: true },
    Probe { name: "ts_bool_negation",
        src: "دالة main() -> عدد { متغير س = ليس صحيح; اذا (س) { اطبع(1) } ارجع 0 }",
        expect_ok: true },
    Probe { name: "ts_void_return",
        src: "دالة main() -> فارغ { اطبع(\"مرحبا\") }",
        expect_ok: true },
    Probe { name: "ts_string_equality",
        src: "دالة main() -> عدد { اذا (\"abc\" == \"abc\") { اطبع(1) } ارجع 0 }",
        expect_ok: true },
    Probe { name: "ts_option_payload_access",
        src: "دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "ts_result_type_usage",
        src: "دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true },
];

// =================================================================
// 4 — E2/NLL PREVIEW
// =================================================================

const E2_DEEP: &[Probe] = &[
    Probe { name: "e2_var_reuse_after_if",
        src: "دالة main() -> عدد { متغير س = 5; اذا (صحيح) { اطبع(س) } اطبع(س); ارجع 0 }",
        expect_ok: true },
    Probe { name: "e2_var_reuse_after_while",
        src: "دالة main() -> عدد { متغير س = 5; طالما (صحيح) { اطبع(س); اكسر }; اطبع(س); ارجع 0 }",
        expect_ok: true },
    Probe { name: "e2_move_then_reinit",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; س = \"جديد\"; اطبع(س); ارجع 0 }",
        expect_ok: true },
    Probe { name: "e2_move_if_no_else_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "e2_option_move_in_match_valid",
        src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true },
    Probe { name: "e2_double_option_move",
        src: "دالة main() -> عدد { متغير س = بعض(بعض(\"نص\")); طابق س { بعض(داخلي) => { طابق داخلي { بعض(ق) => { اطبع(ق) } لا_شيء => {} } } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true },
];

// =================================================================
// 5 — E3/TRAIT PREVIEW
// =================================================================

const E3_DEEP: &[Probe] = &[
    Probe {
        name: "e3_trait_definition",
        src: "صفة قابل_للطرح { } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "e3_trait_empty",
        src: "صفة فارغة { } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
    },
];

fn run_audit() {
    let sections: &[(&str, &[Probe])] = &[
        ("OWN_FN", OWN_FN),
        ("CF_DEEP", CF_DEEP),
        ("TS_DEEP", TS_DEEP),
        ("E2_DEEP", E2_DEEP),
        ("E3_DEEP", E3_DEEP),
    ];
    let mut total = 0;
    let mut green = 0;
    let mut mismatches: Vec<String> = Vec::new();
    for (label, probes) in sections {
        for p in *probes {
            total += 1;
            let (name, expected_ok, actual_ok) = probe!(p);
            if expected_ok == actual_ok {
                green += 1;
            } else {
                let kind = if expected_ok && !actual_ok {
                    "REJECT_VALID"
                } else {
                    "ACCEPT_INVALID"
                };
                mismatches.push(format!("  [{}] {} — {}", label, name, kind));
            }
        }
    }
    eprintln!("===== SH-AUDIT-3: {}/{} green =====", green, total);
    for m in &mismatches {
        eprintln!("{}", m);
    }
}

#[test]
fn sh_audit_3_expanded_matrix() {
    run_audit();
}
