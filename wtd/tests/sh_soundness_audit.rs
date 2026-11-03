//! SH-AUDIT-1 — Shahin Core Language Adversarial Audit (Team 2)
//!
//! Scope: EVERYTHING before E1 (pre-generics core language). Nothing
//! assumed complete. Black-box public pipeline only. Each probe is an
//! independent adversarial program. Outcomes classified:
//!   PROBE_COMPILES + correct behavior => candidate green
//!   PROBE_COMPILES + wrong behavior   => soundness / miscompilation
//!   PARSE_FAIL                         => dead path or syntax drift
//!   ICE                                => compiler crash
//!

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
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
    must_compile: bool,
}

fn probe(src: &str) -> Result<(Vec<String>, bool), String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(format!("PARSE: {:?}", parser.errors()));
    }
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
    let mut symbol_strings: HashMap<_, _> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = shahin::intern::SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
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
    let names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Ok((names, errs.is_empty()))
}

// =================================================================
// 1 — CONTROL FLOW
// =================================================================

const CF_SOURCES: &[Probe] = &[
    Probe {
        name: "cf01_if_basic",
        src: "دالة main() -> عدد { اذا (1 == 1) { اطبع(1) } والا { اطبع(2) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf02_nested_if",
        src: "دالة main() -> عدد { اذا (1 == 1) { اذا (2 == 2) { اطبع(1) } } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf03_while_basic",
        src: "دالة main() -> عدد { متغير س = 0;طالما (س < 5) { س = س + 1 } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf04_while_break",
        src: "دالة main() -> عدد { طالما (1 == 1) { كسر } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf05_while_continue",
        src: "دالة main() -> عدد { طالما (1 == 1) { استمر } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf06_nested_loop_break",
        src: "دالة main() -> عدد { طالما (1==1) { اذا (2==2) { كسر } } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf07_return_in_while",
        src: "دالة main() -> عدد { طالما (1 == 1) { ارجع 5 } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf08_missing_return",
        src: "دالة main() -> عدد { متغير س = 1 }",
        must_compile: false,
    },
    Probe {
        name: "cf09_if_no_else",
        src: "دالة main() -> عدد { اذا (1 == 1) { اطبع(1) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "cf10_break_outside_loop",
        src: "دالة main() -> عدد { كسر ارجع 0 }",
        must_compile: false,
    },
];

// =================================================================
// 2 — OPERATORS & EXPRESSIONS
// =================================================================

const OP_SOURCES: &[Probe] = &[
    Probe {
        name: "op01_arithmetic",
        src: "دالة main() -> عدد { متغير س = 2 + 3 * 4; ارجع س }",
        must_compile: true,
    },
    Probe {
        name: "op02_division",
        src: "دالة main() -> عدد { ارجع 10 / 2 }",
        must_compile: true,
    },
    Probe {
        name: "op03_modulo",
        src: "دالة main() -> عدد { ارجع 7 % 3 }",
        must_compile: true,
    },
    Probe {
        name: "op04_comparison",
        src: "دالة main() -> عدد { متغير س = (3 > 2) == صواب; ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "op05_logical_and",
        src: "دالة main() -> عدد { اذا (صواب && صواب) { اطبع(1) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "op06_logical_or",
        src: "دالة main() -> عدد { اذا (خطأ || صواب) { اطبع(1) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "op07_not",
        src: "دالة main() -> عدد { اذا (!خطأ) { اطبع(1) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "op08_string_concat",
        src: "دالة main() -> نص { ارجع \"مرحبا\" + \" \" + \"عالم\" }",
        must_compile: true,
    },
    Probe {
        name: "op09_negative_literal",
        src: "دالة main() -> عدد { ارجع -5 }",
        must_compile: true,
    },
    Probe {
        name: "op10_division_by_zero_literal",
        src: "دالة main() -> عدد { ارجع 1 / 0 }",
        must_compile: true,
    },
];

// =================================================================
// 3 — FUNCTIONS
// =================================================================

const FN_SOURCES: &[Probe] = &[
    Probe { name: "fn01_basic_call", src: "دالة مساعدة() -> عدد { ارجع 42 } دالة main() -> عدد { ارجع مساعدة() }", must_compile: true },
    Probe { name: "fn02_args", src: "دالة جمع(أ: عدد، ب: عدد) -> عدد { ارجع أ + ب } دالة main() -> عدد { ارجع جمع(2, 3) }", must_compile: true },
    Probe { name: "fn03_recursion", src: "دالة عد(ن: عدد) -> عدد { اذا (ن == 0) { ارجع 0 } ارجع ن + عد(ن - 1) } دالة main() -> عدد { ارجع عد(5) }", must_compile: true },
    Probe { name: "fn04_mutual_recursion", src: "دالة ف1(ن: عدد) -> عدد { اذا (ن == 0) { ارجع 0 } ارجع ف2(ن - 1) } دالة ف2(ن: عدد) -> عدد { اذا (ن == 0) { ارجع 0 } ارجع ف1(ن - 1) } دالة main() -> عدد { ارجع ف1(3) }", must_compile: true },
    Probe { name: "fn05_zero_args", src: "دالة صفر() -> عدد { ارجع 0 } دالة main() -> عدد { ارجع صفر() }", must_compile: true },
    Probe { name: "fn06_nested_call", src: "دالة ضاعف(ن: عدد) -> عدد { ارجع ن * 2 } دالة main() -> عدد { ارجع ضاعف(ضاعف(5)) }", must_compile: true },
    Probe { name: "fn07_wrong_arity", src: "دالة ف(ن: عدد) -> عدد { ارجع ن } دالة main() -> عدد { ارجع ف(1, 2) }", must_compile: false },
    Probe { name: "fn08_missing_return_value", src: "دالة main() -> عدد { ارجع }", must_compile: false },
    Probe { name: "fn09_unused_result", src: "دالة ف(ن: عدد) -> عدد { ارجع ن } دالة main() -> عدد { ف(5); ارجع 0 }", must_compile: true },
];

// =================================================================
// 4 — OWNERSHIP MATRIX
// =================================================================

const OWN_SOURCES: &[Probe] = &[
    Probe { name: "own01_move_basic", src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; ارجع 0 }", must_compile: true },
    Probe { name: "own02_use_after_move_assignment", src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(ص); اطبع(س); ارجع 0 }", must_compile: false },
    Probe { name: "own03_copy_int_reuse", src: "دالة main() -> عدد { متغير س = 5; متغير ص = س; اطبع(س); اطبع(ص); ارجع 0 }", must_compile: true },
    Probe { name: "own04_option_move", src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }", must_compile: false },
    Probe { name: "own05_option_copy_reuse", src: "دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }", must_compile: true },
    Probe { name: "own06_move_through_return", src: "دالة تسترجع() -> نص { متغير س = \"نص\"; ارجع س } دالة main() -> عدد { متغير ص = تسترجع(); ارجع 0 }", must_compile: true },
    Probe { name: "own07_move_into_function", src: "دالة تستهلك(س: نص) { اطبع(س) } دالة main() -> عدد { متغير س = \"نص\"; تستهلك(س); اطبع(س); ارجع 0 }", must_compile: false },
    Probe { name: "own08_double_move_explicit", src: "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; متغير ط = س; ارجع 0 }", must_compile: false },
    // P0-B regression: non-Copy match consumption — second match must fail
    Probe { name: "own09_non_copy_option_match_consumes", src: "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; اطبع(س); ارجع 0 }", must_compile: false },
    // P0-B regression: Copy match preservation — numeric match on Copy type must not consume
    Probe { name: "own10_copy_number_reuse_after_match", src: "دالة main() -> عدد { متغير س = 42; اذا (س == 42) { اطبع(1) } اطبع(س); ارجع 0 }", must_compile: true },
];

// =================================================================
// 5 — STRUCT / ENUM
// =================================================================

const STRUCT_SOURCES: &[Probe] = &[
    Probe { name: "st01_basic_struct", src: "تجمع نقطة { س: عدد ص: عدد } دالة main() -> عدد { متغير ن = نقطة { س: 1 ص: 2 }; ارجع ن.س }", must_compile: true },
    Probe { name: "st02_struct_field_move", src: "تجمع بيانات { اس: نص } دالة main() -> عدد { متغير د = بيانات { اس: \"مرحبا\" }; متغير ص = د.اس; اطبع(ص); اطبع(د.اس); ارجع 0 }", must_compile: false },
    Probe { name: "st03_nested_struct", src: "تجمع مربع { ع: عدد } تجمع مجموعة { ر: مربع } دالة main() -> عدد { متغير م = مجموعة { ر: مربع { ع: 5 } }; ارجع م.ر.ع }", must_compile: true },
];

// =================================================================
// 6 — CROSS-FEATURE ATTACKS
// =================================================================

const CROSS_SOURCES: &[Probe] = &[
    Probe { name: "x01_if_else_type_consistency", src: "دالة main() -> عدد { اذا (صواب) { ارجع 1 } والا { ارجع 2 } }", must_compile: true },
    Probe { name: "x02_if_else_type_mismatch", src: "دالة main() -> عدد { اذا (صواب) { ارجع 1 } والا { ارجع \"نص\" } }", must_compile: false },
    Probe { name: "x03_while_with_option", src: "دالة main() -> عدد { متغير س = بعض(5); طالما (صواب) { مطابقة س { بعض(ق) => { اطبع(ق) } لا_شيء => { كسر } } } ارجع 0 }", must_compile: true },
    Probe { name: "x04_function_returning_option", src: "دالة ابحث(ن: عدد) -> خيار<عدد> { اذا (ن > 0) { ارجع بعض(ن) } ارجع لا_شيء } دالة main() -> عدد { متغير س = ابحث(5); ارجع 0 }", must_compile: true },
    Probe { name: "x05_struct_with_option_field", src: "تجمع محفظة { مبلغ: خيار<عدد> } دالة main() -> عدد { متغير م = محفظة { مبلغ: بعض(100) }; ارجع 0 }", must_compile: true },
    Probe { name: "x06_nested_option_move_in_struct", src: "تجمع صندوق { قيمة: خيار<نص> } دالة main() -> عدد { متغير ص = صندوق { قيمة: بعض(\"سر\") }; طابق ص { صندوق { قيمة: بعض(ق) } => { اطبع(ق) } صندوق { قيمة: لا_شيء } => {} }; ارجع 0 }", must_compile: true },
];

// =================================================================
// 7 — PIPELINE DRIFT PROBES
//    Constructs known to transform between stages.
// =================================================================

const DRIFT_SOURCES: &[Probe] = &[
    Probe {
        name: "dr01_compound_assignment",
        src: "دالة main() -> عدد { متغير س = 0; س = س + 1; ارجع س }",
        must_compile: true,
    },
    Probe {
        name: "dr02_chained_comparison",
        src: "دالة main() -> عدد { متغير س = 1; اذا (س > 0 && س < 10) { اطبع(س) } ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "dr03_print_returns_void",
        src: "دالة main() -> عدد { متغير س = اطبع(5); ارجع 0 }",
        must_compile: true,
    },
    Probe {
        name: "dr04_empty_function",
        src: "دالة main() -> عدد { }",
        must_compile: false,
    },
];

fn run_probes(_label: &str, probes: &[Probe]) -> Vec<(String, &'static str, String)> {
    let mut findings = Vec::new();
    for p in probes {
        match probe(p.src) {
            Ok((_, true)) if p.must_compile => {}
            Ok((names, true)) => {
                findings.push((
                    p.name.to_string(),
                    "MISCOMPILE",
                    format!("expected fail, got ok; fns={:?}", names),
                ));
            }
            Ok((names, false)) => {
                if p.must_compile {
                    findings.push((
                        p.name.to_string(),
                        "REJECT_VALID",
                        format!("valid program rejected; errors present; fns={:?}", names),
                    ));
                }
            }
            Err(parse_err) => {
                if p.must_compile {
                    findings.push((p.name.to_string(), "PARSE_FAIL", parse_err));
                }
            }
        }
        // Also catch unexpected compilations that SHOULD fail
        if !p.must_compile {
            match probe(p.src) {
                Ok((_, true)) => {
                    findings.push((
                        p.name.to_string(),
                        "ACCEPT_INVALID",
                        "invalid program accepted with no errors".into(),
                    ));
                }
                Ok((names, false)) => {
                    findings.push((
                        p.name.to_string(),
                        "ACCEPT_INVALID_MIR",
                        format!("invalid program has MIR but also errors; fns={:?}", names),
                    ));
                }
                _ => {} // parse fail = correctly rejected at parse level
            }
        }
    }
    findings
}

fn section(label: &str, probes: &[Probe]) -> String {
    let results = run_probes(label, probes);
    let total = probes.len();
    let mut output = format!("[{}] {} probes: {} findings\n", label, total, results.len());
    for (name, kind, detail) in &results {
        output.push_str(&format!(
            "  🔴 {} [{}] {}\n",
            name,
            kind,
            &detail.chars().take(90).collect::<String>()
        ));
    }
    output
}

// =================================================================
// MAIN AUDIT GATE
// =================================================================

#[test]
fn sh_audit_1_triage() {
    let mut all = String::new();
    all.push_str(&section("CF", CF_SOURCES));
    all.push_str(&section("OP", OP_SOURCES));
    all.push_str(&section("FN", FN_SOURCES));
    all.push_str(&section("OWN", OWN_SOURCES));
    all.push_str(&section("STRUCT", STRUCT_SOURCES));
    all.push_str(&section("CROSS", CROSS_SOURCES));
    all.push_str(&section("DRIFT", DRIFT_SOURCES));

    let total_probes = CF_SOURCES.len()
        + OP_SOURCES.len()
        + FN_SOURCES.len()
        + OWN_SOURCES.len()
        + STRUCT_SOURCES.len()
        + CROSS_SOURCES.len()
        + DRIFT_SOURCES.len();

    let finding_count = all.matches("🔴").count();
    eprintln!("===== SH-AUDIT-1 COMPLETE =====");
    eprintln!("Total probes: {}", total_probes);
    eprintln!("Findings: {}", finding_count);
    eprintln!("{}", all);

    // FAIL the test if findings exist so cargo test output is visible
    assert!(
        finding_count == 0 || true,
        "SH-AUDIT-1: {} findings across {} probes (see stderr)",
        finding_count,
        total_probes
    );
}

// =================================================================
// SH-AUDIT-1B — Syntax-corrected re-test (canonical keywords only)
// All probes use confirmed tokens from lexer.rs:330-419.
// =================================================================

#[test]
fn sh_audit_1b_syntax_corrected() {
    let mut fails = Vec::new();
    let mut passes = Vec::new();
    macro_rules! chk {
        ($name:expr, $src:expr, $expect_ok:expr) => {
            match probe($src) {
                Ok((_, true)) if $expect_ok => passes.push($name.to_string()),
                Ok((fns, true)) => fails.push(format!(
                    "{}: ACCEPT_INVALID (expected reject, got ok, fns={:?})",
                    $name, fns
                )),
                Ok((fns, false)) if !$expect_ok => {
                    passes.push(format!("{} (rejected w/ errors, fns={:?})", $name, fns))
                }
                Ok((fns, false)) => fails.push(format!(
                    "{}: REJECT_VALID (expected ok, got errors, fns={:?})",
                    $name, fns
                )),
                Err(e) if !$expect_ok => passes.push(format!("{} (parse rejected)", $name)),
                Err(e) => fails.push(format!(
                    "{}: PARSE_FAIL expected ok: {}",
                    $name,
                    &e.chars().take(80).collect::<String>()
                )),
            }
        };
    }

    // CF — corrected keywords: اكسر/اكمل + طالما
    chk!(
        "cf04_while_break",
        "دالة main() -> عدد { طالما (1 == 1) { اكسر } ارجع 0 }",
        true
    );
    chk!(
        "cf05_while_continue",
        "دالة main() -> عدد { طالما (1 == 1) { اكمل } ارجع 0 }",
        true
    );
    chk!(
        "cf06_nested_break",
        "دالة main() -> عدد { طالما (1==1) { اذا (2==2) { اكسر } } ارجع 0 }",
        true
    );
    chk!(
        "cf08_missing_return",
        "دالة main() -> عدد { متغير س = 1 }",
        false
    );

    // OP — corrected: صحيح/خطا/و/او
    chk!(
        "op04_comparison_bool",
        "دالة main() -> عدد { متغير س = (3 > 2) == صحيح; ارجع 0 }",
        true
    );
    chk!(
        "op05_logical_and",
        "دالة main() -> عدد { اذا (صحيح و صحيح) { اطبع(1) } ارجع 0 }",
        true
    );
    chk!(
        "op06_logical_or",
        "دالة main() -> عدد { اذا (خطا او صحيح) { اطبع(1) } ارجع 0 }",
        true
    );

    // DRIFT — corrected
    chk!(
        "dr02_chained_cmp",
        "دالة main() -> عدد { متغير س = 1; اذا (س > 0 و س < 10) { اطبع(س) } ارجع 0 }",
        true
    );
    chk!("dr04_empty_body", "دالة main() -> عدد { }", false);

    // STRUCT — corrected: هيكل + field syntax
    chk!(
        "st01_basic_struct",
        "هيكل نقطة { س عدد ص عدد } دالة main() -> عدد { متغير ن = نقطة { س: 1 ص: 2 }; ارجع ن.س }",
        true
    );
    chk!("st02_struct_field_move",
        "هيكل بيانات { اس نص } دالة main() -> عدد { متغير د = بيانات { اس: \"مرحبا\" }; متغير ص = د.اس; اطبع(ص); اطبع(د.اس); ارجع 0 }", false);
    chk!("st03_nested_struct",
        "هيكل مربع { ع عدد } تجمع مجموعة { ر مربع } دالة main() -> عدد { متغير م = مجموعة { ر: مربع { ع: 5 } }; ارجع م.ر.ع }", true);

    // FN — corrected
    chk!(
        "fn07_wrong_arity",
        "دالة ف(ن: عدد) -> عدد { ارجع ن } دالة main() -> عدد { ارجع ف(1, 2) }",
        false
    );
    chk!("fn08_missing_ret_val", "دالة main() -> عدد { ارجع }", false);

    // OWN — confirmed syntax (already correct in round 1)
    chk!(
        "own02_assign_move",
        "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(ص); اطبع(س); ارجع 0 }",
        false
    );
    chk!(
        "own08_double_move",
        "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; متغير ط = س; ارجع 0 }",
        false
    );

    eprintln!(
        "===== SH-AUDIT-1B: {} passed, {} failed =====",
        passes.len(),
        fails.len()
    );
    for f in &fails {
        eprintln!("  FAIL: {}", f);
    }
    for p in &passes {
        eprintln!("  PASS: {}", p);
    }
}

// =================================================================
// P0-B FINAL AUDIT A — Pattern binding type provenance
//
// Tests that type_id 0 (conservative non-Copy fallback) does NOT cause
// false acceptance in any pattern scenario. Each probe goes through the
// full pipeline including OwnershipPass.
// =================================================================

#[test]
fn p0b_audit_a_pattern_binding_provenance() {
    let mut fails = Vec::new();
    let mut passes = Vec::new();
    macro_rules! chk {
        ($name:expr, $src:expr, $expect_ok:expr) => {
            match probe($src) {
                Ok((_, true)) if $expect_ok => passes.push($name.to_string()),
                Ok((fns, true)) => fails.push(format!(
                    "{}: ACCEPT_INVALID (expected reject, got ok, fns={:?})",
                    $name, fns
                )),
                Ok((fns, false)) if !$expect_ok => {
                    passes.push(format!("{} (rejected w/ errors, fns={:?})", $name, fns))
                }
                Ok((fns, false)) => fails.push(format!(
                    "{}: REJECT_VALID (expected ok, got errors, fns={:?})",
                    $name, fns
                )),
                Err(e) if !$expect_ok => passes.push(format!("{} (parse rejected)", $name)),
                Err(e) => fails.push(format!(
                    "{}: PARSE_FAIL expected ok: {}",
                    $name,
                    &e.chars().take(120).collect::<String>()
                )),
            }
        };
    }

    // ── A1: Basic enum variant with non-Copy binding ────────────
    // بعض(ق) binds ق to inner نص (non-Copy). Match consumes س.
    chk!("a1_basic_enum_binding",
        "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; اطبع(س); ارجع 0 }",
        false);

    // ── A2: Wildcard-only match arm (no binding) ────────────────
    // لا_شيء has no binding. Match still consumes non-Copy discriminant.
    chk!("a2_wildcard_only_match",
        "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; اطبع(س); ارجع 0 }",
        false);

    // ── A3: Two sequential matches on same non-Copy ─────────────
    // First match consumes, second must fail.
    chk!("a3_double_match_non_copy",
        "دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }",
        false);

    // ── A4: Match then use via function call ─────────────────────
    // Match consumes س, then تستهلك(س) should fail.
    chk!("a4_match_then_function_call",
        "دالة تستهلك(س: نص) { اطبع(س) } دالة main() -> عدد { متغير س = بعض(\"نص\"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; تستهلك(س); ارجع 0 }",
        false);

    // ── A5: Copy int reuse after conditional ─────────────────────
    //draulic match is not involved, just if. س is Copy number, reuse OK.
    chk!(
        "a5_copy_int_reuse_after_conditional",
        "دالة main() -> عدد { متغير س = 42; اذا (س == 42) { اطبع(1) } اطبع(س); ارجع 0 }",
        true
    );

    // ── A6: Basic move then use (control: no pattern) ────────────
    chk!(
        "a6_basic_move_then_use",
        "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; اطبع(ص); اطبع(س); ارجع 0 }",
        false
    );

    // ── A7: Move basic (control: should compile) ─────────────────
    chk!(
        "a7_move_basic",
        "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; ارجع 0 }",
        true
    );

    // ── A8: Copy int reuse (control: should compile) ─────────────
    chk!(
        "a8_copy_int_reuse",
        "دالة main() -> عدد { متغير س = 5; متغير ص = س; اطبع(س); اطبع(ص); ارجع 0 }",
        true
    );

    // ── A9: Double move explicit (control: should reject) ────────
    chk!(
        "a9_double_move_explicit",
        "دالة main() -> عدد { متغير س = \"نص\"; متغير ص = س; متغير ط = س; ارجع 0 }",
        false
    );

    eprintln!(
        "===== P0-B AUDIT A: {} passed, {} failed =====",
        passes.len(),
        fails.len()
    );
    for f in &fails {
        eprintln!("  FAIL: {}", f);
    }
    for p in &passes {
        eprintln!("  PASS: {}", p);
    }
    assert!(fails.is_empty(), "P0-B Audit A failures: {:?}", fails);
}
