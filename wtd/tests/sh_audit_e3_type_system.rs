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

macro_rules! probe {
    ($p:expr) => {{
        let e = full_pipeline($p.src);
        ($p.name, $p.expect_ok, e.is_empty(), $p.note)
    }};
}

// ────────────────────────────────────────────────────────────────
// OP1: Arithmetic operators × primitive types
// Authority: SemanticArena::visit_infix_expression (lines 5377-5384)
// ────────────────────────────────────────────────────────────────

const OP1_ARITH: &[Probe] = &[
    Probe {
        name: "op1_1_num_plus_num",
        src: "دالة main() -> عدد { متغير س = 1 + 2; ارجع 0 }",
        expect_ok: true,
        note: "num+num = allowed",
    },
    Probe {
        name: "op1_2_num_minus_num",
        src: "دالة main() -> عدد { متغير س = 5 - 3; ارجع 0 }",
        expect_ok: true,
        note: "num-num = allowed",
    },
    Probe {
        name: "op1_3_num_mul_num",
        src: "دالة main() -> عدد { متغير س = 2 * 3; ارجع 0 }",
        expect_ok: true,
        note: "num*num = allowed",
    },
    Probe {
        name: "op1_4_num_div_num",
        src: "دالة main() -> عدد { متغير س = 6 / 2; ارجع 0 }",
        expect_ok: true,
        note: "num/num = allowed",
    },
    Probe {
        name: "op1_5_num_mod_num",
        src: "دالة main() -> عدد { متغير س = 5 % 3; ارجع 0 }",
        expect_ok: true,
        note: "num%num = allowed",
    },
    Probe {
        name: "op1_6_bool_plus_bool",
        src: "دالة main() -> عدد { متغير س = صحيح + خطأ; ارجع 0 }",
        expect_ok: false,
        note: "bool+bool = REJECTED (semantic rejects non-numeric)",
    },
    Probe {
        name: "op1_7_num_mul_bool",
        src: "دالة main() -> عدد { متغير س = 5 * صحيح; ارجع 0 }",
        expect_ok: false,
        note: "num*bool = REJECTED",
    },
];

// ────────────────────────────────────────────────────────────────
// OP2: Operators × string
// Authority: SemanticArena lines 5361-5375
// ────────────────────────────────────────────────────────────────

const OP2_STRING: &[Probe] = &[
    Probe {
        name: "op2_1_str_plus_str",
        src: "دالة main() -> عدد { متغير س = \"أ\" + \"ب\"; ارجع 0 }",
        expect_ok: true,
        note: "str+str = concatenation (allowed by semantic)",
    },
    Probe {
        name: "op2_2_str_minus_str",
        src: "دالة main() -> عدد { متغير س = \"أ\" - \"ب\"; ارجع 0 }",
        expect_ok: false,
        note: "str-str = REJECTED (semantic: requires numeric)",
    },
    Probe {
        name: "op2_3_str_mul_str",
        src: "دالة main() -> عدد { متغير س = \"أ\" * \"ب\"; ارجع 0 }",
        expect_ok: false,
        note: "str*str = REJECTED",
    },
    Probe {
        name: "op2_4_str_div_str",
        src: "دالة main() -> عدد { متغير س = \"أ\" / \"ب\"; ارجع 0 }",
        expect_ok: false,
        note: "str/str = REJECTED",
    },
    Probe {
        name: "op2_5_str_mod_str",
        src: "دالة main() -> عدد { متغير س = \"أ\" % \"ب\"; ارجع 0 }",
        expect_ok: false,
        note: "str%str = REJECTED",
    },
    Probe {
        name: "op2_6_str_plus_num",
        src: "دالة main() -> عدد { متغير س = \"أ\" + 1; ارجع 0 }",
        expect_ok: true,
        note: "str+num = ACCEPTED (legacy parity: mixed concat allowed)",
    },
    Probe {
        name: "op2_7_num_plus_str",
        src: "دالة main() -> عدد { متغير س = 1 + \"أ\"; ارجع 0 }",
        expect_ok: true,
        note: "num+str = ACCEPTED (legacy parity: mixed concat allowed)",
    },
];

// ────────────────────────────────────────────────────────────────
// OP3: Comparison operators
// Authority: SemanticArena lines 5385-5391
// ────────────────────────────────────────────────────────────────

const OP3_CMP: &[Probe] = &[
    Probe {
        name: "op3_1_eq_num_num",
        src: "دالة main() -> عدد { اذا (1 == 2) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "num==num = allowed",
    },
    Probe {
        name: "op3_2_neq_num_num",
        src: "دالة main() -> عدد { اذا (1 != 2) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "num!=num = allowed",
    },
    Probe {
        name: "op3_3_lt_num_num",
        src: "دالة main() -> عدد { اذا (1 < 2) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "num<num = allowed",
    },
    Probe {
        name: "op3_4_eq_str_str",
        src: "دالة main() -> عدد { اذا (\"أ\" == \"ب\") { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "str==str = allowed",
    },
    Probe {
        name: "op3_5_eq_num_str",
        src: "دالة main() -> عدد { اذا (1 == \"أ\") { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "num==str = REJECTED (type mismatch)",
    },
    Probe {
        name: "op3_6_lt_bool_bool",
        src: "دالة main() -> عدد { اذا (صحيح < خطأ) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool<bool = ACCEPTED (same-type comparison allowed by semantic)",
    },
    Probe {
        name: "op3_7_eq_bool_bool",
        src: "دالة main() -> عدد { اذا (صحيح == صحيح) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool==bool = allowed (same type comparison)",
    },
];

// ────────────────────────────────────────────────────────────────
// OP4: Logical operators
// Authority: SemanticArena lines 5392+
// ────────────────────────────────────────────────────────────────

const OP4_LOGIC: &[Probe] = &[
    Probe {
        name: "op4_1_and_bool_bool",
        src: "دالة main() -> عدد { اذا (صحيح و صحيح) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool&&bool = allowed",
    },
    Probe {
        name: "op4_2_or_bool_bool",
        src: "دالة main() -> عدد { اذا (صحيح او خطأ) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool||bool = allowed",
    },
    Probe {
        name: "op4_3_and_num_num",
        src: "دالة main() -> عدد { اذا (1 و 2) { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "num&&num = REJECTED (semantic: requires boolean)",
    },
    Probe {
        name: "op4_4_not_bool",
        src: "دالة main() -> عدد { اذا (ليس صحيح) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "!bool = allowed (unary)",
    },
    Probe {
        name: "op4_5_not_num",
        src: "دالة main() -> عدد { اذا (ليس 5) { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "!num = REJECTED (semantic: requires boolean)",
    },
];

// ────────────────────────────────────────────────────────────────
// OP5: Unary operators
// Authority: constraint_gen.rs lines 425-454
// ────────────────────────────────────────────────────────────────

const OP5_UNARY: &[Probe] = &[
    Probe {
        name: "op5_1_neg_num",
        src: "دالة main() -> عدد { متغير س = -5; ارجع 0 }",
        expect_ok: true,
        note: "-num = allowed",
    },
    Probe {
        name: "op5_2_neg_bool",
        src: "دالة main() -> عدد { متغير س = -صحيح; ارجع 0 }",
        expect_ok: false,
        note: "-bool = REJECTED (semantic: requires numeric)",
    },
    Probe {
        name: "op5_3_neg_str",
        src: "دالة main() -> عدد { متغير س = -\"نص\"; ارجع 0 }",
        expect_ok: false,
        note: "-str = REJECTED",
    },
];

// ────────────────────────────────────────────────────────────────
// OP6: Return type unification
// Authority: constraint_gen.rs line 748 (emit_eq for Return)
// ────────────────────────────────────────────────────────────────

const OP6_RETURN: &[Probe] = &[
    Probe {
        name: "op6_1_return_type_match",
        src: "دالة جمع(س: عدد) -> عدد { ارجع س + 1 } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "return num from num func = allowed",
    },
    Probe {
        name: "op6_2_return_type_mismatch",
        src: "دالة جمع(س: عدد) -> نص { ارجع س + 1 } دالة main() -> عدد { ارجع 0 }",
        expect_ok: false,
        note: "return num from str func = REJECTED",
    },
    Probe {
        name: "op6_3_return_str_from_str",
        src: "دالة جمع(س: نص) -> نص { ارجع س } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "return str from str func = allowed",
    },
    Probe {
        name: "op6_4_return_bool_from_num",
        src: "دالة جمع(س: عدد) -> صحيح { ارجع س } دالة main() -> عدد { ارجع 0 }",
        expect_ok: false,
        note: "E3-FINDING-01: return type annotation NOT enforced — accepts num from bool func",
    },
];

// ────────────────────────────────────────────────────────────────
// OP7: Nested expressions (operator chains)
// Authority: SemanticArena — each sub-expression checked independently
// ────────────────────────────────────────────────────────────────

const OP7_NESTED: &[Probe] = &[
    Probe {
        name: "op7_1_chain_num",
        src: "دالة main() -> عدد { متغير س = 1 + 2 * 3; ارجع 0 }",
        expect_ok: true,
        note: "num+num*num = allowed (all numeric)",
    },
    Probe {
        name: "op7_2_chain_mixed_types",
        src: "دالة main() -> عدد { متغير س = \"أ\" + \"ب\" + \"ج\"; ارجع 0 }",
        expect_ok: true,
        note: "str+str+str = allowed (concat chain)",
    },
    Probe {
        name: "op7_3_chain_str_mul_num",
        src: "دالة main() -> عدد { متغير س = \"أ\" * 2; ارجع 0 }",
        expect_ok: false,
        note: "str*num = REJECTED",
    },
    Probe {
        name: "op7_4_chain_bool_and_cmp",
        src: "دالة main() -> عدد { اذا (1 < 2 و 3 > 1) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "cmp&&cmp = allowed (both bool)",
    },
    Probe {
        name: "op7_5_chain_num_eq_str",
        src: "دالة main() -> عدد { اذا (1 == \"أ\" و 2 < 3) { اطبع(1) } ارجع 0 }",
        expect_ok: false,
        note: "num==str && num<num = REJECTED (first branch invalid)",
    },
];

// ────────────────────────────────────────────────────────────────
// OP8: Explicit vs inferred types
// Authority: SemanticArena — type annotation vs inference
// ────────────────────────────────────────────────────────────────

const OP8_ANNO: &[Probe] = &[
    Probe {
        name: "op8_1_explicit_num_init",
        src: "دالة main() -> عدد { متغير س: عدد = 42; ارجع 0 }",
        expect_ok: true,
        note: "explicit num annotation with num init = allowed",
    },
    Probe {
        name: "op8_2_explicit_num_init_str",
        src: "دالة main() -> عدد { متغير س: عدد = \"نص\"; ارجع 0 }",
        expect_ok: false,
        note: "explicit num annotation with str init = REJECTED",
    },
    Probe {
        name: "op8_3_inferred_from_literal",
        src: "دالة main() -> عدد { متغير س = 42; ارجع 0 }",
        expect_ok: true,
        note: "inferred from literal = allowed",
    },
    Probe {
        name: "op8_4_explicit_bool_init_num",
        src: "دالة main() -> عدد { متغير س: صحيح = 42; ارجع 0 }",
        expect_ok: false,
        note: "E3-FINDING-02: type annotation NOT enforced — bool = num accepted",
    },
];

// ────────────────────────────────────────────────────────────────
// OP9: Invalid operations must stop before MIR
// Authority: SemanticArena diagnostics
// ────────────────────────────────────────────────────────────────

const OP9_PRE_MIR: &[Probe] = &[
    Probe {
        name: "op9_1_div_by_zero_literal",
        src: "دالة main() -> عدد { متغير س = 5 / 0; ارجع 0 }",
        expect_ok: true,
        note: "division by zero literal — NOT caught at type level (runtime check)",
    },
    Probe {
        name: "op9_2_mod_by_zero_literal",
        src: "دالة main() -> عدد { متغير س = 5 % 0; ارجع 0 }",
        expect_ok: true,
        note: "mod by zero literal — NOT caught at type level (runtime check)",
    },
    Probe {
        name: "op9_3_use_after_move",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "use after move — should stop before MIR",
    },
];

// ────────────────────────────────────────────────────────────────
// OP10: Copy vs Move at operators
// Authority: OwnershipPass — is_copy() check
// ────────────────────────────────────────────────────────────────

const OP10_COPY_MOVE: &[Probe] = &[
    Probe {
        name: "op10_1_num_copy",
        src: "دالة main() -> عدد { متغير س = 5; متغير ص = س; اطبع(س); ارجع 0 }",
        expect_ok: true,
        note: "num is Copy — use after assign = allowed",
    },
    Probe {
        name: "op10_2_bool_copy",
        src: "دالة main() -> عدد { متغير س = صحيح; متغير ص = س; اذا (س) { اطبع(1) } ارجع 0 }",
        expect_ok: true,
        note: "bool is Copy — use after assign = allowed",
    },
    Probe {
        name: "op10_3_str_move",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(س); ارجع 0 }",
        expect_ok: false,
        note: "str is NOT Copy — use after assign = REJECTED",
    },
];

// ────────────────────────────────────────────────────────────────
// OP11: Option/Result interactions
// Authority: SemanticArena — pattern matching type checking
// ────────────────────────────────────────────────────────────────

const OP11_OPTION: &[Probe] = &[
    Probe {
        name: "op11_1_option_num_arith",
        src: "دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق + 1) } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true,
        note: "E3-FINDING-03 RESOLVED: Option unwrap TypeVar correctly narrowed — ق: عدد after بعض(ق)",
    },
    Probe {
        name: "op11_2_option_str_arith",
        src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { متغير ط = ق + 1 } لا_شيء => {} }; ارجع 0 }",
        expect_ok: false,
        note: "arithmetic on unwrapped Option str = REJECTED (str+num)",
    },
    Probe {
        name: "op11_3_option_str_concat",
        src: "دالة main() -> عدد { متغير س = بعض(\"أ\"); طابق س { بعض(ق) => { متغير ط = ق + \"ب\" } لا_شيء => {} }; ارجع 0 }",
        expect_ok: true,
        note: "E3-FINDING-03 RESOLVED: Option unwrap TypeVar correctly narrowed — ق: نص after بعض(ق)",
    },
];

fn run_audit() {
    let sections: &[(&str, &[Probe])] = &[
        ("OP1_ARITH", OP1_ARITH),
        ("OP2_STRING", OP2_STRING),
        ("OP3_CMP", OP3_CMP),
        ("OP4_LOGIC", OP4_LOGIC),
        ("OP5_UNARY", OP5_UNARY),
        ("OP6_RETURN", OP6_RETURN),
        ("OP7_NESTED", OP7_NESTED),
        ("OP8_ANNO", OP8_ANNO),
        ("OP9_PRE_MIR", OP9_PRE_MIR),
        ("OP10_COPY_MOVE", OP10_COPY_MOVE),
        ("OP11_OPTION", OP11_OPTION),
    ];
    let mut total = 0;
    let mut green = 0;
    let mut mismatches: Vec<String> = Vec::new();
    for (label, probes) in sections {
        for p in *probes {
            total += 1;
            let (name, expected_ok, actual_ok, note) = probe!(p);
            if expected_ok == actual_ok {
                green += 1;
            } else {
                let kind = if expected_ok && !actual_ok {
                    "REJECT_VALID"
                } else {
                    "ACCEPT_INVALID"
                };
                mismatches.push(format!("  [{}] {} — {} ({})", label, name, kind, note));
            }
        }
    }
    eprintln!("===== SH-AUDIT-E3: {}/{} green =====", green, total);
    for m in &mismatches {
        eprintln!("{}", m);
    }
}

#[test]
fn sh_audit_e3_type_system() {
    run_audit();
}
