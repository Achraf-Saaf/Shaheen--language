//! SH-AUDIT-2 — Core Expansion Audit (Team 2)
//!
//! Six categories: Ownership Matrix, Control Flow, Type System,
//! E2 Preview, E3 Preview. Harness reaches Parser → Semantic → OwnershipPass → MIR.
//! All syntax uses canonical tokens from lexer.rs:330-419.

use std::collections::HashMap;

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
// 1 — OWNERSHIP MATRIX
// =================================================================

const OWN: &[Probe] = &[
    Probe { name: "own_assign_move", src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(ص); اطبع(س); ارجع 0 }", expect_ok: false },
    Probe { name: "own_arg_move", src: "دالة تستهلك(س: نص) { اطبع(س) } دالة main() -> عدد { متغير س = \"نص\"; تستهلك(س); اطبع(س); ارجع 0 }", expect_ok: false },
    Probe { name: "own_return_move", src: "دالة تسترجع() -> نص { متغير س = \"نص\"; ارجع س } دالة main() -> عدد { متغير ص = تسترجع(); ارجع 0 }", expect_ok: true },
    Probe { name: "own_double_move", src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; متغير ط = س; ارجع 0 }", expect_ok: false },
    Probe { name: "own_copy_int_reuse", src: "دالة main() -> عدد { متغير س = 5; متغير ص = س; اطبع(س); اطبع(ص); ارجع 0 }", expect_ok: true },
    Probe { name: "own_copy_payload_reuse", src: "دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }", expect_ok: true },
    Probe { name: "own_option_move", src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }", expect_ok: false },
    Probe { name: "own_nested_move", src: "دالة main() -> عدد { متغير س = بعض(بعض(\"نص\")); طابق س { بعض(داخلي) => { طابق داخلي { بعض(ق) => { اطبع(ق) } لا_شيء => {} } } لا_شيء => {} }; طابق س { بعض(مرة) => { اطبع(9) } لا_شيء => {} }; ارجع 0 }", expect_ok: false },
];

// =================================================================
// 2 — CONTROL FLOW
// =================================================================

const CF: &[Probe] = &[
    Probe { name: "cf_loop_move_break", src: "دالة main() -> عدد { متغير س = \"نص\"; طالما (صحيح) { متغير ص = س; اكسر }; اطبع(س); ارجع 0 }", expect_ok: false },
    Probe { name: "cf_if_move_one_branch", src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س }; اطبع(س); ارجع 0 }", expect_ok: false },
    Probe { name: "cf_if_move_other_branch", src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س } والا { اطبع(س) }; ارجع 0 }", expect_ok: true },
    Probe { name: "cf_return_in_loop", src: "دالة main() -> عدد { طالما (صحيح) { ارجع 5 } ارجع 0 }", expect_ok: true },
    Probe { name: "cf_missing_return", src: "دالة main() -> عدد { متغير س = 1 }", expect_ok: false },
    Probe { name: "cf_empty_body", src: "دالة main() -> عدد { }", expect_ok: false },
    Probe { name: "cf_nested_if_return", src: "دالة main() -> عدد { اذا (صحيح) { اذا (صحيح) { ارجع 1 } } ارجع 0 }", expect_ok: true },
    Probe { name: "cf_loop_no_term", src: "دالة main() -> عدد { طالما (صحيح) { } ارجع 0 }", expect_ok: true },
    Probe { name: "cf_match_move_one_arm_reuse", src: "دالة main() -> عدد { متغير س = \"نص\"; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; اطبع(س); ارجع 0 }", expect_ok: false },
    Probe { name: "cf_loop_borrow_then_move", src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); متغير ط = &س; متغير ص = س; ارجع 0 }", expect_ok: false },
];

// =================================================================
// 3 — TYPE SYSTEM
// =================================================================

const TS: &[Probe] = &[
    Probe {
        name: "ts_int_arith",
        src: "دالة main() -> عدد { ارجع 2 + 3 * 4 }",
        expect_ok: true,
    },
    Probe {
        name: "ts_string_concat",
        src: "دالة main() -> نص { ارجع \"مرحبا\" + \" \" + \"عالم\" }",
        expect_ok: true,
    },
    Probe {
        name: "ts_type_mismatch_return",
        src: "دالة main() -> عدد { ارجع \"نص\" }",
        expect_ok: false,
    },
    Probe {
        name: "ts_bool_in_arith",
        src: "دالة main() -> عدد { ارجع صحيح + 1 }",
        expect_ok: false,
    },
    Probe {
        name: "ts_int_in_string_op",
        src: "دالة main() -> نص { ارجع 42 + \"نص\" }",
        expect_ok: false,
    },
    Probe {
        name: "ts_division_zero_literal",
        src: "دالة main() -> عدد { ارجع 1 / 0 }",
        expect_ok: true,
    },
    Probe {
        name: "ts_function_return_mismatch",
        src: "دالة ف() -> عدد { ارجع \"خطأ\" } دالة main() -> عدد { ارجع ف() }",
        expect_ok: false,
    },
    Probe {
        name: "ts_chained_bool",
        src: "دالة main() -> عدد { متغير س = 1; اذا (س > 0 و س < 10) { اطبع(س) } ارجع 0 }",
        expect_ok: true,
    },
];

// =================================================================
// 4 — E2 PREVIEW (NLL / references)
// =================================================================

const E2: &[Probe] = &[
    Probe {
        name: "e2_basic_reference",
        src: "دالة main() -> عدد { متغير س = 5; اطبع(س); ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "e2_borrow_then_move",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = &س; متغير ط = س; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "e2_borrow_across_if",
        src: "دالة main() -> عدد { متغير س = 5; اذا (صحيح) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
    },
];

// =================================================================
// 5 — E3 PREVIEW (traits)
// =================================================================

const E3: &[Probe] = &[Probe {
    name: "e3_trait_basic",
    src: "صفة مقارنة { } دالة main() -> عدد { ارجع 0 }",
    expect_ok: true,
}];

fn run_audit() {
    let sections: &[(&str, &[Probe])] =
        &[("OWN", OWN), ("CF", CF), ("TS", TS), ("E2", E2), ("E3", E3)];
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
    eprintln!("===== SH-AUDIT-2: {}/{} green =====", green, total);
    for m in &mismatches {
        eprintln!("{}", m);
    }
}

#[test]
fn sh_audit_2_core_expansion() {
    run_audit();
}
