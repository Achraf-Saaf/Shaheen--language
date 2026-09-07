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
    note: &'static str,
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
    let node_type_ids: HashMap<_, _> = sema.iter_node_type_ids().map(|(n, tid)| (n, tid.0)).collect();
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
        ($p.name, $p.expect_ok, e.is_empty(), $p.note)
    }};
}

// ────────────────────────────────────────────────────────────────
// C1: If/Else — Condition Type + Branch Consistency
// Authority: SemanticArena::visit_if_statement (line 4511)
//            check_condition_boolean (line 3447)
// ────────────────────────────────────────────────────────────────

const C1_IF: &[Probe] = &[
    Probe {
        name: "c1_1_if_bool_condition",
        src: "دالة main() -> عدد { اذا (صحيح) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool condition = allowed",
    },
    Probe {
        name: "c1_2_if_num_condition",
        src: "دالة main() -> عدد { اذا (1) { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "num condition = REJECTED (semantic: must be boolean)",
    },
    Probe {
        name: "c1_3_if_str_condition",
        src: "دالة main() -> عدد { اذا (\"نص\") { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "str condition = REJECTED",
    },
    Probe {
        name: "c1_4_if_else_type_mismatch",
        src: "دالة جمع() -> عدد { اذا (صحيح) { ارجع 5 } والا { ارجع \"نص\" } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: false,
        note: "return num from if, str from else = REJECTED (type mismatch)",
    },
    Probe {
        name: "c1_5_if_else_type_match",
        src: "دالة جمع() -> عدد { اذا (صحيح) { ارجع 5 } والا { ارجع 10 } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "return num from both branches = allowed",
    },
    Probe {
        name: "c1_6_if_no_else",
        src: "دالة main() -> عدد { اذا (صحيح) { اطبع(1) }; ارجع 0 }",
        expect_ok: true,
        note: "if without else = allowed",
    },
    Probe {
        name: "c1_7_if_condition_with_cmp",
        src: "دالة main() -> عدد { اذا (1 < 2) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "comparison as condition = allowed (result is bool)",
    },
];

// ────────────────────────────────────────────────────────────────
// C2: Match — Exhaustiveness + Type Consistency
// Authority: Arena semantic_arena.rs:4547 (NO exhaustiveness)
//            Legacy semantic/mod.rs:6260 (HAS exhaustiveness)
// FINDING: Arena pass has NO exhaustiveness check
// ────────────────────────────────────────────────────────────────

const C2_MATCH: &[Probe] = &[
    Probe {
        name: "c2_1_match_bool_exhaustive",
        src: "دالة main() -> عدد { طابق صحيح { صحيح => 1, خطأ => 2 } ارجع 0 }",
        expect_ok: true,
        note: "bool match all variants = allowed",
    },
    Probe {
        name: "c2_2_match_bool_incomplete",
        src: "دالة main() -> عدد { طابق صحيح { صحيح => 1 } ارجع 0 }",
        expect_ok: false,
        note: "E4-FINDING-01: bool match missing false arm (arena may accept — NO exhaustiveness)",
    },
    Probe {
        name: "c2_3_match_with_wildcard",
        src: "دالة main() -> عدد { طابق 1 { 1 => \"أ\", 2 => \"ب\", _ => \"ج\" } ارجع 0 }",
        expect_ok: true,
        note: "wildcard covers all = allowed",
    },
    Probe {
        name: "c2_4_match_duplicate_pattern",
        src: "دالة main() -> عدد { طابق 1 { 1 => \"أ\", 1 => \"ب\" } ارجع 0 }",
        expect_ok: false,
        note: "E4-FINDING-02: duplicate pattern (arena may accept — no unreachable check)",
    },
    Probe {
        name: "c2_5_match_arm_type_mismatch",
        src: "دالة main() -> عدد { طابق صحيح { صحيح => 1, خطأ => \"نص\" } ارجع 0 }",
        expect_ok: false,
        note: "E4-FINDING-05: match arm type mismatch ACCEPTED — num vs str not caught by arena",
    },
    Probe {
        name: "c2_6_match_exhaustive_optional",
        src: "دالة main() -> عدد { متغير ن = بعض(42); طابق ن { بعض(ص) => { اطبع(ص) } لا_شيء => { اطبع(0) } }; ارجع 0 }",
        expect_ok: true,
        note: "E4 Integration: exhaustive Optional match (بعض + لا_شيء) — E3 Optional + E4 match checker end-to-end",
    },
    Probe {
        name: "c2_7_match_incomplete_optional",
        src: "دالة main() -> عدد { متغير ن = بعض(42); طابق ن { بعض(ص) => { اطبع(ص) } }; ارجع 0 }",
        expect_ok: false,
        note: "E4 Integration: non-exhaustive Optional match (missing لا_شيء) — should be REJECTED by exhaustiveness",
    },
    Probe {
        name: "c2_8_match_nested",
        src: "دالة main() -> عدد { طابق صحيح { صحيح => { طابق 1 { 1 => 1, _ => 2 } } خطأ => 3 } ارجع 0 }",
        expect_ok: true,
        note: "nested match = allowed",
    },
    Probe {
        name: "c2_9_match_string_wildcard",
        src: "دالة main() -> عدد { طابق \"مرحبا\" { \"مرحبا\" => 1, _ => 2 } ارجع 0 }",
        expect_ok: true,
        note: "string match with wildcard = allowed",
    },
    Probe {
        name: "c2_10_match_string_no_wildcard",
        src: "دالة main() -> عدد { طابق \"مرحبا\" { \"مرحبا\" => 1, \"عالم\" => 2 } ارجع 0 }",
        expect_ok: false,
        note: "string match without wildcard = REJECTED (requires wildcard)",
    },
    Probe {
        name: "c2_11_match_number_wildcard",
        src: "دالة main() -> عدد { طابق 1 { 1 => 1, 2 => 2, _ => 3 } ارجع 0 }",
        expect_ok: true,
        note: "number match with wildcard = allowed",
    },
    Probe {
        name: "c2_12_match_number_no_wildcard",
        src: "دالة main() -> عدد { طابق 1 { 1 => 1, 2 => 2 } ارجع 0 }",
        expect_ok: false,
        note: "number match without wildcard = REJECTED (requires wildcard)",
    },
    Probe {
        name: "c2_13_match_string_duplicate",
        src: "دالة main() -> عدد { طابق \"مرحبا\" { \"مرحبا\" => 1, \"مرحبا\" => 2, _ => 3 } ارجع 0 }",
        expect_ok: false,
        note: "duplicate string pattern = REJECTED (redundant pattern)",
    },
];

// ────────────────────────────────────────────────────────────────
// C3: Loop — While/For + Break/Continue
// Authority: SemanticArena::visit_while_statement (line 4743)
//            visit_break_statement (line 4616)
//            visit_continue_statement (line 4629)
// ────────────────────────────────────────────────────────────────

const C3_LOOP: &[Probe] = &[
    Probe {
        name: "c3_1_while_break",
        src: "دالة main() -> عدد { طالما (صحيح) { اكسر }; ارجع 0 }",
        expect_ok: true,
        note: "break inside while = allowed",
    },
    Probe {
        name: "c3_2_break_outside_loop",
        src: "دالة main() -> عدد { اكسر; ارجع 0 }",
        expect_ok: false,
        note: "break outside loop = REJECTED",
    },
    Probe {
        name: "c3_3_continue_outside_loop",
        src: "دالة main() -> عدد { أكمل; ارجع 0 }",
        expect_ok: false,
        note: "continue outside loop = REJECTED",
    },
    Probe {
        name: "c3_4_for_loop",
        src: "دالة main() -> عدد { لكل س من 0 الى 5 { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "Shahin-style for loop = allowed",
    },
    Probe {
        name: "c3_4b_cfor_loop_analyzed",
        src: "دالة main() -> عدد { لكل (س = 0; س < 5; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "E4-FINDING-04 CLOSED (C4.4): C-style for = Node::CStyleForStatement, converted + analyzed by keep arena visitors",
    },
    Probe {
        name: "c3_5_while_num_condition",
        src: "دالة main() -> عدد { طالما (1) { اكسر }; ارجع 0 }",
        expect_ok: false,
        note: "while(num) = REJECTED (must be boolean)",
    },
    Probe {
        name: "c3_6_continue_in_loop",
        src: "دالة main() -> عدد { طالما (صحيح) { أكمل; اكسر }; ارجع 0 }",
        expect_ok: true,
        note: "continue inside loop = allowed",
    },
];

// ────────────────────────────────────────────────────────────────
// C4: Nested Control Flow
// Authority: ownership_pass.rs snapshot/restore/merge
// ────────────────────────────────────────────────────────────────

const C4_NESTED: &[Probe] = &[
    Probe {
        name: "c4_1_if_inside_while",
        src: "دالة main() -> عدد { طالما (صحيح) { اذا (صحيح) { اكسر } }; ارجع 0 }",
        expect_ok: true,
        note: "break inside if inside while = allowed",
    },
    Probe {
        name: "c4_2_while_inside_if",
        src: "دالة main() -> عدد { اذا (صحيح) { طالما (صحيح) { اكسر } }; ارجع 0 }",
        expect_ok: true,
        note: "while inside if = allowed",
    },
    Probe {
        name: "c4_3_match_inside_while",
        src: "دالة main() -> عدد { طالما (صحيح) { طابق صحيح { صحيح => اكسر, خطأ => {} } }; ارجع 0 }",
        expect_ok: true,
        note: "break inside match arm inside while = allowed",
    },
    Probe {
        name: "c4_4_deeply_nested_if",
        src: "دالة main() -> عدد { اذا (صحيح) { اذا (صحيح) { اذا (صحيح) { اطبع(1) } }; ارجع 0 }",
        expect_ok: true,
        note: "deeply nested if = allowed",
    },
    Probe {
        name: "c4_5_while_in_while",
        src: "دالة main() -> عدد { طالما (صحيح) { طالما (صحيح) { اكسر } }; ارجع 0 }",
        expect_ok: true,
        note: "nested while = allowed (inner break only)",
    },
];

// ────────────────────────────────────────────────────────────────
// C5: Control Flow + Ownership Interaction
// Authority: ownership_pass.rs snapshot/restore/merge
//            Tests: while → if → match → move → break/continue
// ────────────────────────────────────────────────────────────────

const C5_CF_OWN: &[Probe] = &[
    Probe {
        name: "c5_1_move_in_if_then_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س }; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "move in if then use after = REJECTED (ownership)",
    },
    Probe {
        name: "c5_2_move_in_while_scoped",
        src: "دالة main() -> عدد { متغير س = \"نص\"; طالما (صحيح) { متغير ص = س; اكسر }; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "move in while body then use after = REJECTED (ownership)",
    },
    Probe {
        name: "c5_3_move_in_if_else_both",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { متغير ص = س } والا { متغير ط = س }; ارجع 0 }",
        expect_ok: true,
        note: "move in both if/else branches = allowed (branches exclusive)",
    },
    Probe {
        name: "c5_4_borrow_in_while_then_move",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ر = &س; طالما (صحيح) { اكسر }; متغير ص = س; ارجع 0 }",
        expect_ok: false,
        note: "borrow then move after loop = REJECTED (borrow still live)",
    },
    Probe {
        name: "c5_5_move_in_match_arm_scoped",
        src: "دالة main() -> عدد { متغير س = \"نص\"; طابق صحيح { صحيح => { متغير ص = س } خطأ => {} }; ارجع 0 }",
        expect_ok: true,
        note: "move in match arm scoped = allowed (arm scope)",
    },
    Probe {
        name: "c5_6_if_while_match_move_chain",
        src: "دالة main() -> عدد { متغير س = \"نص\"; اذا (صحيح) { طالما (صحيح) { طابق صحيح { صحيح => { متغير ص = س } خطأ => {} }; اكسر } }; ارجع 0 }",
        expect_ok: true,
        note: "if → while → match → move = allowed (deep scope)",
    },
];

// ────────────────────────────────────────────────────────────────
// C6: Return Type Consistency Across Control Flow
// Authority: E3-FINDING-01 (return type not enforced)
// These probes TEST whether return type IS enforced
// ────────────────────────────────────────────────────────────────

const C6_RETURN: &[Probe] = &[
    Probe {
        name: "c6_1_return_from_if_both",
        src: "دالة جمع() -> عدد { اذا (صحيح) { ارجع 5 } والا { ارجع 10 } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "return num from both branches = allowed",
    },
    Probe {
        name: "c6_2_return_from_while",
        src: "دالة جمع() -> عدد { طالما (صحيح) { ارجع 5 } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "return from inside while = allowed",
    },
    Probe {
        name: "c6_3_return_type_mismatch_if",
        src: "دالة جمع() -> عدد { اذا (صحيح) { ارجع 5 } والا { ارجع \"نص\" } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: false,
        note: "return num from if, str from else = REJECTED (type mismatch)",
    },
    Probe {
        name: "c6_4_no_return_value",
        src: "دالة جمع() -> عدد { اذا (صحيح) { ارجع } والا { ارجع 5 } } دالة main() -> عدد { ارجع 0 }",
        expect_ok: false,
        note: "return without value in num func = REJECTED",
    },
];

// ────────────────────────────────────────────────────────────────
// C7: Phase Boundary — Does program stop before MIR?
// For every ACCEPT_INVALID in C2 (match exhaustiveness),
// we verify: does the program actually produce MIR?
// ────────────────────────────────────────────────────────────────

const C7_PHASE: &[Probe] = &[
    Probe {
        name: "c7_1_invalid_prog_stops_before_mir",
        src: "دالة main() -> عدد { اكسر; ارجع 0 }",
        expect_ok: false,
        note: "break outside loop — must stop before MIR",
    },
    Probe {
        name: "c7_2_type_error_stops_before_mir",
        src: "دالة main() -> عدد { متغير س = \"نص\" - \"نص\"; ارجع 0 }",
        expect_ok: false,
        note: "str - str — must stop before MIR",
    },
    Probe {
        name: "c7_3Ownership_error_stops_before_mir",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "use after move — must stop before MIR",
    },
];

fn run_audit() {
    let sections: &[(&str, &[Probe])] = &[
        ("C1_IF", C1_IF),
        ("C2_MATCH", C2_MATCH),
        ("C3_LOOP", C3_LOOP),
        ("C4_NESTED", C4_NESTED),
        ("C5_CF_OWN", C5_CF_OWN),
        ("C6_RETURN", C6_RETURN),
        ("C7_PHASE", C7_PHASE),
    ];
    let mut total = 0;
    let mut green = 0;
    let mut findings: Vec<String> = Vec::new();
    let mut mismatches: Vec<String> = Vec::new();
    for (label, probes) in sections {
        for p in *probes {
            total += 1;
            let (name, expected_ok, actual_ok, note) = probe!(p);
            if expected_ok == actual_ok {
                green += 1;
                if note.contains("FINDING") {
                    findings.push(format!("  [{}] {} — CONFIRMED ({})", label, name, note));
                }
            } else {
                let kind = if expected_ok && !actual_ok {
                    "REJECT_VALID"
                } else {
                    "ACCEPT_INVALID"
                };
                if note.contains("FINDING") {
                    findings.push(format!("  [{}] {} — {} ({})", label, name, kind, note));
                } else {
                    mismatches.push(format!("  [{}] {} — {} ({})", label, name, kind, note));
                }
            }
        }
    }
    eprintln!("===== SH-AUDIT-E4: {}/{} green =====", green, total);
    if !findings.is_empty() {
        eprintln!("--- E4 FINDINGS (confirmed) ---");
        for f in &findings {
            eprintln!("{}", f);
        }
    }
    if !mismatches.is_empty() {
        eprintln!("--- UNEXPECTED MISMATCHES ---");
        for m in &mismatches {
            eprintln!("{}", m);
        }
    }
}

#[test]
fn sh_audit_e4_control_flow() {
    run_audit();
}

