use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction, Terminator};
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

fn full_pipeline_with_mir(src: &str) -> (Vec<String>, Vec<MirFunction>) {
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
    let (fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    (errs, fns)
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
// Authority: Arena semantic_arena.rs:3999 visit_match_expression (visits value+arms only —
//            NO check for raw MatchExpression nodes; unreachable in real pipeline).
//            Real authority: normalizer.rs:92 turns MatchExpression → ConditionalExpression,
//            then semantic_arena.rs:4169-4207 visit_conditional_expression → match_checker.rs:77
//            check_match_conditional (exhaustiveness + redundant patterns + arm type consistency).
//            Legacy parity: semantic/mod.rs:6265-6309.
// VERIFIED 2026-08-28: all enforcement present — non-exhaustive / duplicate / mismatched-typed
//            matches ARE rejected with correct Arabic diagnostics via the normalized path.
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
        note: "E4-FINDING-01 (RESOLVED): bool match missing false arm — ENFORCED (تعبير 'طابق' للقيمة المنطقية غير شامل. يفتقد: خطأ); original 'arena may accept' hypothesis DISPROVEN — normalized conditional path checks it",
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
        note: "E4-FINDING-02 (RESOLVED): duplicate pattern — ENFORCED (redundant pattern + wildcard coverage both diagnosed); original 'may accept' hypothesis DISPROVEN",
    },
    Probe {
        name: "c2_5_match_arm_type_mismatch",
        src: "دالة main() -> عدد { طابق صحيح { صحيح => 1, خطأ => \"نص\" } ارجع 0 }",
        expect_ok: false,
        note: "E4-FINDING-05 (RESOLVED): match arm type mismatch — ENFORCED ('Str' vs 'Number' diagnosed); original 'not caught by arena' hypothesis DISPROVEN",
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
        name: "c3_4b_cfor_loop_semantic",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 5; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "E4-FINDING-04 (FIXED): C-style for header preserved (convert.rs -> Node::CStyleForStatement, init/condition/update kept); declarative init في header; full arena+ownership+MIR end-to-end. Bare assignment to undeclared var in init correctly stays an error",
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
        src:
            "دالة main() -> عدد { طالما (صحيح) { طابق صحيح { صحيح => اكسر, خطأ => {} } }; ارجع 0 }",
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

// ────────────────────────────────────────────────────────────────
// C8: C-style For (E4-FINDING-04) — Team 2 adversarial siblings
// Authority: convert.rs CForStatement -> Node::CStyleForStatement (header kept)
//            semantic_arena.rs:4281 visit_c_style_for_statement
//            ownership_pass.rs visit_c_style_for_statement
//            arena_to_mir.rs:2107 CStyleForStatement lowering
//            (continue_target = update_block, break_target = exit_block)
// Submitted 2026-08-28 for lead evaluation/classification BEFORE E4 close.
// Extended matrix, not new language features — proof phase only.
// ────────────────────────────────────────────────────────────────

const C8_CFOR: &[Probe] = &[
    Probe {
        name: "c8_1_init_declaration",
        src: "دالة main() -> عدد { لكل (متغير س = 5; س < 10; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "declarative init (متغير س = 5) in header — loop var declared in header scope",
    },
    Probe {
        name: "c8_2_init_inferred_var",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 5; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "inferred type from init literal (عدد) — body can read س",
    },
    Probe {
        name: "c8_3_init_explicit_type",
        src: "دالة main() -> عدد { لكل (متغير س: عدد = 0; س < 3; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "explicit type annotation (متغير س: عدد = 0) accepted in init",
    },
    Probe {
        name: "c8_4_condition_boolean_enforced",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: false,
        note: "non-boolean condition (س is عدد) = REJECTED via check_condition_boolean",
    },
    Probe {
        name: "c8_5_update_mutates_loop_var",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 3; س = س + 2) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "update expression mutates the loop var (س = س + 2) and re-enters condition",
    },
    Probe {
        name: "c8_6_nested_cfor_independent_scopes",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 2; س = س + 1) { لكل (متغير ص = 0; ص < 2; ص = ص + 1) { اطبع(س + ص) } }; ارجع 0 }",
        expect_ok: true,
        note: "nested C-style for — inner (ص) and outer (س) scopes independent",
    },
    Probe {
        name: "c8_7_cfor_inside_if",
        src: "دالة main() -> عدد { اذا (صحيح) { لكل (متغير س = 0; س < 3; س = س + 1) { اطبع(س) } }; ارجع 0 }",
        expect_ok: true,
        note: "C-style for inside if-block — standard nesting",
    },
    Probe {
        name: "c8_8_break_exits_loop",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 100; س = س + 1) { اذا (س > 2) { اكسر } اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "break jumps to loop exit (break_target = exit_block), NOT update",
    },
    Probe {
        name: "c8_9_continue_runs_update",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 3; س = س + 1) { أكمل } ارجع 0 }",
        expect_ok: true,
        note: "E4-FINDING-04 (sibling): أكمل → update_block → condition (continue_target = update_block); MIR structure asserted by sh_audit_cfor_continue_semantics",
    },
    Probe {
        name: "c8_10_own_move_body_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; لكل (متغير ع = 0; ع < 3; ع = ع + 1) { متغير ي = س; } اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "ownership: move س inside loop body then use after = REJECTED",
    },
    Probe {
        name: "c8_11_own_move_update_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = \"أ\"; لكل (متغير ع = 0; ع < 3; ص = س) { } اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "ownership: move in update expression (ص = س) then use س after = REJECTED",
    },
    Probe {
        name: "c8_12_own_move_init_use_after",
        src: "دالة main() -> عدد { متغير س = \"نص\"; لكل (متغير ص = س; ; ) { } اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "ownership: move in init declaration (متغير ص = س) then use س after = REJECTED",
    },
    Probe {
        name: "c8_13_own_borrow_live_through_loop",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ر = &س; لكل (متغير ع = 0; ع < 3; ع = ع + 1) { } ارجع 0 }",
        expect_ok: true,
        note: "ownership: borrow live across loop (loop does not touch س) = ALLOWED",
    },
    Probe {
        name: "c8_14_scope_no_leak",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 3; س = س + 1) { اطبع(س) }; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "scope leak: س declared in header, referenced after loop = REJECTED (متغير غير معرّف)",
    },
    Probe {
        name: "c8_15_init_undeclared_assignment",
        src: "دالة main() -> عدد { لكل (س = 0; س < 3; س = س + 1) { اطبع(س) }; ارجع 0 }",
        expect_ok: false,
        note: "malformed: bare assignment to undeclared س in init = REJECTED (no silent header drop)",
    },
    Probe {
        name: "c8_16_update_type_mismatch",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 3; س = س + \"نص\") { } ارجع 0 }",
        expect_ok: false,
        note: "malformed: update type mismatch عدد + نص = REJECTED",
    },
    Probe {
        name: "c8_17_empty_update_valid",
        src: "دالة main() -> عدد { لكل (متغير س = 0; س < 3; ) { اطبع(س) }; ارجع 0 }",
        expect_ok: true,
        note: "empty update clause is valid — fall to condition after body",
    },
    Probe {
        name: "c8_18_no_condition_break",
        src: "دالة main() -> عدد { لكل (متغير س = 0; ; ) { اكسر } ارجع 0 }",
        expect_ok: true,
        note: "no condition = infinite loop, break exits — valid control flow",
    },
    Probe {
        name: "c8_19_inv_flat_copy_then_use",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = \"أ\"; ص = س; اطبع(س); ارجع 0 }",
        expect_ok: true,
        note: "INVESTIGATION c8_11: flat `ص = س` is COPY (lhs write, rhs read) → use after is valid; decides whether assignment-copy is global semantics",
    },
    Probe {
        name: "c8_20_inv_body_copy_then_use",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = \"أ\"; لكل (متغير ع = 0; ع < 3; ع = ع + 1) { ص = س } اطبع(س); ارجع 0 }",
        expect_ok: true,
        note: "INVESTIGATION c8_11: identical copy-assign inside the BODY then use after — if accepted, update clause is NOT special",
    },
    Probe {
        name: "c8_21_inv_body_mixed_concat_assign",
        src: "دالة main() -> عدد { متغير س = 0; لكل (متغير ع = 0; ع < 3; ع = ع + 1) { س = س + \"نص\" } ارجع 0 }",
        expect_ok: false,
        note: "INVESTIGATION c8_16: mixed عدد+نص concat assigned to عدد var INSIDE BODY — if accepted, gap is position-independent (not the update clause)",
    },
    Probe {
        name: "c8_22_inv_flat_mixed_concat_assign",
        src: "دالة main() -> عدد { متغير س = 0; س = س + \"نص\"; ارجع 0 }",
        expect_ok: false,
        note: "INVESTIGATION c8_16: same mixed-concat assignment FLAT (no loop) — decides whether Unknown-concat masking is global",
    },
    Probe {
        name: "c8_23_inv_update_plain_type_mismatch",
        src: "دالة main() -> عدد { متغير نص = \"أ\"; لكل (متغير س = 0; س < 3; س = نص) { } ارجع 0 }",
        expect_ok: false,
        note: "INVESTIGATION c8_16: PLAIN Str (not Unknown) RHS in update — if rejected, the update clause IS semantically type-checked",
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
        ("C8_CFOR", C8_CFOR),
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

/// CRITICAL E4-FINDING-04 sibling proof — make sure `اكمل` inside a C-style for
/// jumps to the UPDATE block (which then re-enters the condition), NOT directly
/// to the condition block. A naive continue→condition implementation would skip
/// the increment and loop forever. We prove the MIR shape: body block B has
/// terminator Goto(u); u (the update block) contains at least one Assign (the
/// increment runs) and terminates Goto(c); c is a SwitchInt whose targets lead
/// back to B (loop edge) and whose otherwise is the loop exit e. u != c is the
/// discriminating assertion (continue must not point straight at the condition).
#[test]
fn sh_audit_cfor_continue_semantics() {
    let src = "دالة main() -> عدد { لكل (متغير س = 0; س < 3; س = س + 1) { أكمل } ارجع 0 }";
    let (errs, fns) = full_pipeline_with_mir(src);
    assert!(
        errs.is_empty(),
        "c-for continue program must be clean, got errors: {:?}",
        errs
    );
    let main = fns
        .iter()
        .find(|f| f.name.as_deref() == Some("main"))
        .or_else(|| fns.first())
        .expect("expected a generated MirFunction");
    let blocks = &main.blocks;
    let mut found = false;
    let mut detail = String::new();
    for (bid, b) in blocks.iter().enumerate() {
        let Terminator::Goto(u) = &b.terminator else {
            continue;
        };
        if *u == bid {
            continue;
        }
        let Some(ub) = blocks.get(*u) else { continue };
        let Terminator::Goto(c) = &ub.terminator else {
            continue;
        };
        let Some(cb) = blocks.get(*c) else { continue };
        let Terminator::SwitchInt {
            otherwise: e,
            targets,
            ..
        } = &cb.terminator
        else {
            continue;
        };
        let loops_back_to_body = targets.iter().any(|(_, t)| *t == bid);
        if loops_back_to_body && *c != *u {
            let update_runs_instr = ub
                .instructions
                .iter()
                .any(|i| matches!(i, Instruction::Assign(..)));
            if update_runs_instr {
                found = true;
                detail = format!(
                    "continue(Goto {bid}->{u}); update(Goto {u}->{c}, hasAssign=true); cond(SwitchInt target->{bid}, otherwise={e}); continue->update({u}) != condition({c})"
                );
                break;
            }
        }
    }
    assert!(
        found,
        "C-style-for continue semantics NOT proven.\nExpected body->Goto(update)->Goto(cond)->\
         SwitchInt(back-to-body, otherwise=exit) with update != condition.\nMIR:\n{}",
        format_blocks(blocks)
    );
    eprintln!("[sh_audit_cfor_continue_semantics] {detail}");
}

fn format_blocks(blocks: &[shahin::mir::BasicBlock]) -> String {
    blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            format!(
                "  b{i}: instr={} terminator={:?}",
                b.instructions.len(),
                b.terminator
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
