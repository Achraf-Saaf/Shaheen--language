//! Team 2 — E3-F03 Pattern-Match Type Narrowing ADVERSARIAL probe.
//!
//! INVESTIGATION ONLY. No source edits, no existing-test edits.
//!
//! Hypothesis under test: `semantic_arena.rs::visit_conditional_expression`
//! (Pattern branch ~4124-4161) calls `visit_node(arena, *p)` on the arm pattern
//! BEFORE `push_scope()`, so pattern-argument bindings are registered in the
//! scope ENCLOSING the whole conditional and persist after `pop_scope()`.
//! When `narrowed_pattern_vars` is empty (other arm / default arm / after the
//! match) those leaked bindings are typed as bare TypeVars
//! (semantic_arena.rs:3813 fallback + :5063), and TypeVars are skippable in
//! `types_compatible` (:2207), `check_type_compatible` (:2951), and infix
//! numeric checks (:4476), so misuse out-of-scope is silently accepted.
//!
//! Cross-checks: E4-F05 arm-type consistency for unannotated fns (blocks that
//! end in `ارجع` never set a node type -> match_checker::check_arm_types sees
//! Unknown -> skips), and enum-variant validation (nonexistent variant becomes
//! a TypeVar leak when a default arm suppresses exhaustiveness).
//!
//! This file prints ASCII verdicts only. It runs the arena (`shahin::check`)
//! AND the legacy oracle (SemanticAnalyzer on the normalized program) and
//! reports agreement/disagreement. It makes NO hard assertions.

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;

struct Probe {
    name: &'static str,
    src: &'static str,
    expect_ok: bool,
    note: &'static str,
}

fn arena_verdict(src: &str) -> Result<Vec<String>, Vec<String>> {
    shahin::check(src)
}

fn legacy_verdict(src: &str) -> Result<Vec<String>, Vec<String>> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }
    let normalized = normalize_program(&program);
    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalized);
    let errs = legacy.errors();
    if errs.is_empty() {
        Ok(errs)
    } else {
        Err(errs)
    }
}

fn cps(s: &str) -> Vec<u32> {
    s.chars().map(|c| c as u32).take(16).collect()
}

const PROBES: &[Probe] = &[
    // ── CONTROL: E3 P0-C gate and Option sanity ────────────────────────
    Probe {
        name: "ctl1_e3_p0c_num_narrow",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع 0 } } }",
        expect_ok: true,
        note: "E3 P0-C control (p0c_option_some_num_used_as_num).",
    },
    Probe {
        name: "ctl2_opt_missing_none_reject",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س } } ارجع 0 }",
        expect_ok: false,
        note: "Option match without لا_شئ and no wildcard - exhaustiveness.",
    },
    Probe {
        name: "ctl3_bare_binding_catchall",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { س => { ارجع س } } }",
        expect_ok: false,
        note: "bare binding binds WHOLE Optional(Number); return Optional where عدد expected.",
    },
    // ── CAT-A: narrowed-var escaping the arm scope ─────────────────────
    Probe {
        name: "a1_binding_in_other_arm",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { ارجع س } } }",
        expect_ok: false,
        note: "س bound in بعض arm used in لا_شئ arm - out of scope, expect REJECT.",
    },
    Probe {
        name: "a2_binding_after_match",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { ارجع 0 } } ارجع س }",
        expect_ok: false,
        note: "س used AFTER the whole match - out of scope, expect REJECT.",
    },
    Probe {
        name: "a3_binding_in_default_arm",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, _ => { ارجع س } } }",
        expect_ok: false,
        note: "س used in wildcard default arm - out of scope, expect REJECT.",
    },
    Probe {
        name: "a4_same_name_in_both_arms",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س + 1 }, لا_شئ => { ارجع س + 2 } } }",
        expect_ok: false,
        note: "لا_شئ arm references س which only بعض binds - expect REJECT.",
    },
    // ── CAT-X: the escape leak is type-POLYMORPHIC (worse than scoping) ─
    Probe {
        name: "x1_escape_numeric_ctx",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { ارجع س * 2 } } }",
        expect_ok: false,
        note: "escaped س used in numeric * - TypeVar skippable in infix, expect REJECT.",
    },
    Probe {
        name: "x2_escape_annotated_str",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { متغير ص: نص = س; ارجع 0 } } }",
        expect_ok: false,
        note: "escaped س annotated as نص - types_compatible(Str,TypeVar)=true, expect REJECT.",
    },
    Probe {
        name: "x3_escape_if_condition",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { اذا س { ارجع 0 } } } ارجع 0 }",
        expect_ok: false,
        note: "escaped س in if-condition - observe (TypeVar NOT Unknown so cond check may still reject).",
    },
    // ── CAT-B: Option narrowing payload types ──────────────────────────
    Probe {
        name: "b1_bool_payload_narrow_ok",
        src: "دالة foo() -> منطق { متغير خ = بعض(صحيح); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع خطأ } } }",
        expect_ok: true,
        note: "bool payload narrows to Boolean - expect OK.",
    },
    Probe {
        name: "b2_bool_payload_as_num_reject",
        src: "دالة foo() -> عدد { متغير خ = بعض(صحيح); طابق خ { بعض(س) => { ارجع س + 1 }, لا_شئ => { ارجع 0 } } }",
        expect_ok: false,
        note: "bool payload in numeric arithmetic - expect REJECT.",
    },
    Probe {
        name: "b3_str_payload_mul_reject",
        src: "دالة foo() -> عدد { متغير خ = بعض(\"أ\"); طابق خ { بعض(س) => { ارجع س * 2 }, لا_شئ => { ارجع 0 } } }",
        expect_ok: false,
        note: "str payload in numeric * - expect REJECT.",
    },
    // ── CAT-C: payload-less لا_شئ edge cases ──────────────────────────
    Probe {
        name: "c1_none_with_binding_parse",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ(ص) => { ارجع ص } } }",
        expect_ok: false,
        note: "binding on payload-less لا_شئ - parser likely errors; observe.",
    },
    Probe {
        name: "c2_none_value_discriminant",
        src: "دالة foo() -> عدد { متغير خ = لا_شئ; طابق خ { بعض(س) => { ارجع 0 }, لا_شئ => { ارجع 1 } } }",
        expect_ok: true,
        note: "disc itself is None value (Optional(Unknown)) - observe.",
    },
    // ── CAT-D: user enum narrowing / exhaustiveness ────────────────────
    Probe {
        name: "d1_enum_full_match_ok",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { لون::أحمر => { ارجع 1 }, لون::أخضر => { ارجع 2 } } }",
        expect_ok: true,
        note: "full user-enum coverage, qualified patterns - expect OK.",
    },
    Probe {
        name: "d2_enum_missing_variant_reject",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { لون::أحمر => { ارجع 1 } } ارجع 0 }",
        expect_ok: false,
        note: "enum match missing أخضر, no wildcard - expect REJECT (exhaustiveness).",
    },
    Probe {
        name: "d3_enum_payload_narrow_ok",
        src: "نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة معالجة(ر: نتيجة) -> عدد { طابق ر { نتيجة::نجاح(ق) => { ارجع ق }, نتيجة::فشل(س) => { ارجع 0 } } }",
        expect_ok: true,
        note: "user enum payload narrows ق to Number - expect OK if enum payload typed.",
    },
    Probe {
        name: "d4_enum_payload_narrow_misuse",
        src: "نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة معالجة(ر: نتيجة) -> عدد { طابق ر { نتيجة::نجاح(ق) => { ارجع 0 }, نتيجة::فشل(س) => { ارجع س * 2 } } }",
        expect_ok: false,
        note: "نص payload in * - expect REJECT (narrow to Str).",
    },
    Probe {
        name: "d5_enum_duplicate_variant_reject",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { لون::أحمر => { ارجع 1 }, لون::أحمر => { ارجع 2 }, لون::أخضر => { ارجع 3 } } }",
        expect_ok: false,
        note: "duplicate variant arm - expect REJECT (redundant pattern).",
    },
    Probe {
        name: "d6_enum_orphan_binding_coverage",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { س => { ارجع 1 } } }",
        expect_ok: false,
        note: "bare binding is catch-all => single arm match on enum: OK coverage-wise but return optional?? none; observe.",
    },
    // ── CAT-M: nonexistent / mismatched variants (should be rejected) ──
    Probe {
        name: "m1_some_pattern_on_user_enum",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { بعض(س) => { ارجع س }, _ => { ارجع 0 } } }",
        expect_ok: false,
        note: "بعض is NOT a لون variant; default silences exhaustiveness, س should be REJECTED as unbound/wrong.",
    },
    Probe {
        name: "m2_qualified_nonexistent_variant",
        src: "نوع لون { أحمر، أخضر } دالة foo(ل: لون) -> عدد { طابق ل { لون::أخضر_داكن(س) => { ارجع س }, _ => { ارجع 0 } } }",
        expect_ok: false,
        note: "qualifies variant that does not exist in لون; expect REJECT.",
    },
    Probe {
        name: "n1_enum_payload_extra_binding",
        src: "نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة معالجة(ر: نتيجة) -> عدد { طابق ر { نتيجة::نجاح(ق، ص) => { ارجع ص }, _ => { ارجع 0 } } }",
        expect_ok: false,
        note: "variant has 1 field, pattern has 2 bindings; extra binding ص should be REJECTED.",
    },
    // ── CAT-E: cross-arm body type consistency (E4-F05) ────────────────
    Probe {
        name: "e1_unannotated_arm_mismatch",
        src: "دالة foo() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } } }",
        expect_ok: false,
        note: "arms return عدد / نص in unannotated fn - expect REJECT (E4-F05 consistency).",
    },
    Probe {
        name: "e2_annotated_arm_mismatch",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } } }",
        expect_ok: false,
        note: "arm2 returns نص in عدد fn - expect REJECT.",
    },
    // ── CAT-BL: bool exhaustiveness ────────────────────────────────────
    Probe {
        name: "bl1_bool_match_missing_arm",
        src: "دالة foo(س: منطق) -> عدد { طابق س { صحيح => { ارجع 1 } } ارجع 0 }",
        expect_ok: false,
        note: "bool match missing خطأ arm - expect REJECT (exhaustiveness).",
    },
    // ── CAT-F: nested Option narrowing ─────────────────────────────────
    Probe {
        name: "f1_nested_narrow_ok",
        src: "دالة foo() -> عدد { متغير خ = بعض(بعض(1)); طابق خ { بعض(داخلي) => { طابق داخلي { بعض(ق) => { ارجع ق }, لا_شئ => { ارجع 0 } } }, لا_شئ => { ارجع 0 } } }",
        expect_ok: true,
        note: "double-some narrow through two levels - expect OK.",
    },
    Probe {
        name: "f2_nested_narrow_misuse",
        src: "دالة foo() -> عدد { متغير خ = بعض(بعض(\"أ\")); طابق خ { بعض(داخلي) => { طابق داخلي { بعض(ق) => { ارجع ق * 2 }, لا_شئ => { ارجع 0 } } }, لا_شئ => { ارجع 0 } } }",
        expect_ok: false,
        note: "inner payload نص in * - expect REJECT.",
    },
    // ── CAT-G: narrowed var vs annotation mismatch ─────────────────────
    Probe {
        name: "g1_narrow_num_annotated_str",
        src: "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { متغير نتيجة: نص = س; ارجع 0 }, لا_شئ => { ارجع 0 } } }",
        expect_ok: false,
        note: "E3 cross_annotation_option_mismatch re-verify - expect REJECT.",
    },
    Probe {
        name: "g2_narrow_str_annotated_num",
        src: "دالة foo() -> عدد { متغير خ = بعض(\"أ\"); طابق خ { بعض(س) => { متغير نتيجة: عدد = س; ارجع 0 }, لا_شئ => { ارجع 0 } } }",
        expect_ok: false,
        note: "narrowed Str into عدد annotation - expect REJECT.",
    },
    // ── CAT-H: Unknown discriminants ───────────────────────────────────
    Probe {
        name: "h1_unknown_disc_accept",
        src: "دالة foo() -> عدد { متغير خ = لا_شئ; طابق خ { بعض(س) => { ارجع س + 1 }, لا_شئ => { ارجع 0 } } }",
        expect_ok: true,
        note: "Unknown payload arithmetic - observe arena vs legacy.",
    },
];

fn run_probe(p: &Probe) -> (bool, bool, String, String) {
    let a = arena_verdict(p.src);
    let l = legacy_verdict(p.src);
    let a_ok = a.is_ok();
    let l_ok = l.is_ok();
    let a_err = match a {
        Ok(_) => String::new(),
        Err(e) => format!("{:?}", e.first().map(|m| cps(m)).unwrap_or_default()),
    };
    let l_err = match l {
        Ok(_) => String::new(),
        Err(e) => format!("{:?}", e.first().map(|m| cps(m)).unwrap_or_default()),
    };
    (a_ok, l_ok, a_err, l_err)
}

#[test]
fn sh_audit_e3_f03_team2() {
    let mut total = 0;
    let mut agreed = 0;
    let mut mismatches: Vec<String> = Vec::new();
    let mut findings: Vec<String> = Vec::new();

    for p in PROBES {
        total += 1;
        let (a_ok, l_ok, a_err, l_err) = run_probe(p);
        if a_ok == l_ok {
            agreed += 1;
        }

        let a_verdict = if a_ok { "PASS" } else { "REJECT" };
        let l_verdict = if l_ok { "PASS" } else { "REJECT" };
        let match_kind = if p.expect_ok == a_ok {
            "match".to_string()
        } else if a_ok {
            "ACCEPT_INVALID".to_string()
        } else {
            "REJECT_VALID".to_string()
        };

        let line = format!(
            "[{}] {} a={} l={} {} (exp={} | {})\n     arena_err_cp={}\n     legacy_err_cp={}",
            a_verdict, p.name, a_verdict, l_verdict, match_kind, p.expect_ok, p.note, a_err, l_err
        );
        eprintln!("{}", line);
        if p.expect_ok != a_ok {
            let kind = if a_ok {
                "ACCEPT_INVALID"
            } else {
                "REJECT_VALID"
            };
            mismatches.push(format!(
                "  {}: {} (arena) vs legacy={} — {}",
                kind, p.name, l_verdict, p.note
            ));
        }
        if !a_ok == !l_ok {} // keep agree used
        if a_ok != p.expect_ok || (p.expect_ok && a_ok != l_ok) {
            findings.push(format!("  [FINDING] {}", line));
        }
    }

    eprintln!(
        "===== SH-AUDIT-E3-F03-TEAM2: probes={} arena/legacy-agree={} =====",
        total, agreed
    );
    eprintln!("--- ORACLE MISMATCHES ({}) ---", mismatches.len());
    for m in &mismatches {
        eprintln!("{}", m);
    }
    eprintln!("--- FINDINGS ---");
    for f in &findings {
        eprintln!("{}", f);
    }
}
