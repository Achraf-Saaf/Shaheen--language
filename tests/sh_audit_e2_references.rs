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

// C1: Shared Borrow — &س
// Authority: OwnershipPass registers BorrowKind::Shared
const C1_SHARED: &[Probe] = &[
    Probe {
        name: "c1_1_shared_read_after",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر = &س; اطبع(س); ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c1_2_shared_multiple_refs",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر1 = &س; متغير ر2 = &س; اطبع(س); ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c1_3_shared_move_blocks",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ر = &س; متغير ص = س; ارجع 0 }",
        expect_ok: false,
    },
];

// C2: Mutable Borrow — &mut س
// Authority: OwnershipPass registers BorrowKind::Mutable
const C2_MUTABLE: &[Probe] = &[
    Probe {
        name: "c2_1_mut_borrow_valid",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر = &mut س; ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c2_2_use_during_mut_borrow",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر = &mut س; اطبع(س); ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c2_3_assign_during_mut_borrow",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر = &mut س; س = 100; ارجع 0 }",
        expect_ok: false,
    },
];

// C3: Borrow then Move
// Authority: OwnershipPass — move check against live borrows
const C3_BORROW_MOVE: &[Probe] = &[
    Probe {
        name: "c3_1_move_during_active_borrow",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ر = &س; متغير ص = س; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c3_2_move_after_borrow_drops",
        src: "دالة main() -> عدد { متغير ص = \"نص\"; { متغير ر = &ص }; متغير ط = ص; ارجع 0 }",
        expect_ok: true,
    },
];

// C4: Mutable Aliasing
// Authority: OwnershipPass — conflict detection on BorrowKind::Mutable
const C4_ALIAS: &[Probe] = &[
    Probe {
        name: "c4_1_double_mut_borrow",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر1 = &mut س; متغير ر2 = &mut س; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c4_2_mut_borrow_scoped",
        src:
            "دالة main() -> عدد { متغير س = 42; { متغير ر1 = &mut س }; متغير ر2 = &mut س; ارجع 0 }",
        expect_ok: true,
    },
];

// C5: Shared + Mutable Conflict
// Authority: OwnershipPass — shared and mutable borrows conflict
const C5_SHARED_MUT: &[Probe] = &[
    Probe {
        name: "c5_1_shared_then_mut",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر1 = &س; متغير ر2 = &mut س; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c5_2_mut_then_shared",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر1 = &mut س; متغير ر2 = &س; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c5_3_shared_ends_then_mut",
        src: "دالة main() -> عدد { متغير س = 42; { متغير ر1 = &س }; متغير ر2 = &mut س; ارجع 0 }",
        expect_ok: true,
    },
];

// C6: Lifetime Across Branches — leverages snapshot/restore/merge
// Authority: OwnershipPass — snapshot before branches, merge after
const C6_BRANCHES: &[Probe] = &[
    Probe {
        name: "c6_1_mut_borrow_scoped_in_if",
        src: "دالة main() -> عدد { متغير س = 42; اذا (صحيح) { متغير ر = &mut س }; اطبع(س); ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c6_2_use_during_borrow_in_if",
        src: "دالة main() -> عدد { متغير س = 42; متغير ر = &mut س; اذا (صحيح) { اطبع(س) }; ارجع 0 }",
        expect_ok: false,
    },
    Probe {
        name: "c6_3_shared_in_if_mut_in_else",
        src: "دالة main() -> عدد { متغير س = 42; اذا (صحيح) { متغير ر = &س } والا { متغير ر2 = &mut س }; ارجع 0 }",
        expect_ok: true,
    },
];

// C7: Loop Lifetime
// Authority: OwnershipPass — snapshot/restore for while loops
const C7_LOOPS: &[Probe] = &[
    Probe {
        name: "c7_1_shared_borrow_in_loop",
        src: "دالة main() -> عدد { متغير س = 42; طالما (صحيح) { متغير ر = &س; اكسر }; ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c7_2_mut_borrow_in_loop",
        src: "دالة main() -> عدد { متغير س = 42; طالما (صحيح) { متغير ر = &mut س; اكسر }; ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c7_3_borrow_survives_loop_scope",
        src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ر = &س; طالما (صحيح) { اكسر }; متغير ص = س; ارجع 0 }",
        expect_ok: false,
    },
];

// C8: Partial Borrows (if struct supported)
// Authority: OwnershipPass — place-based borrow on fields
const C8_PARTIAL: &[Probe] = &[
    Probe {
        name: "c8_1_partial_borrow_valid",
        src: "هيكل بيانات { ع: عدد, ب: عدد } دالة main() -> عدد { متغير س = بيانات { ع: 1, ب: 2 }; متغير ر = &س.ع; اطبع(س.ب); ارجع 0 }",
        expect_ok: true,
    },
    Probe {
        name: "c8_2_partial_borrow_same_field",
        src: "هيكل بيانات { ع: عدد } دالة main() -> عدد { متغير س = بيانات { ع: 1 }; متغير ر1 = &س.ع; متغير ر2 = &mut س.ع; ارجع 0 }",
        expect_ok: false,
    },
];

fn run_audit() {
    let sections: &[(&str, &[Probe])] = &[
        ("C1_SHARED", C1_SHARED),
        ("C2_MUTABLE", C2_MUTABLE),
        ("C3_BORROW_MOVE", C3_BORROW_MOVE),
        ("C4_ALIAS", C4_ALIAS),
        ("C5_SHARED_MUT", C5_SHARED_MUT),
        ("C6_BRANCHES", C6_BRANCHES),
        ("C7_LOOPS", C7_LOOPS),
        ("C8_PARTIAL", C8_PARTIAL),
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
    eprintln!("===== SH-AUDIT-E2: {}/{} green =====", green, total);
    for m in &mismatches {
        eprintln!("{}", m);
    }
}

#[test]
fn sh_audit_e2_nll_references() {
    run_audit();
}
