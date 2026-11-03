//! Team 1 — E3-F01 Type-Enforcement Closure INVESTIGATION probe.
//!
//! Gate being investigated: `e3_c15_result_eq_same_type_ok`
//!   (tests/e3_type_system_hardening.rs:626) — currently FAILS because
//!   `shahin::check()` returns Err for `ر == ر` where `ر: نتيجه<عدد، نص>`.
//!
//! Authority traced (semantic_arena.rs): the `==`/`!=`/`<`/`>`/`<=`/`>=`
//! branch in `visit_infix_expression` (semantic_arena.rs:4510-4516) rejects
//! when `!lt_unresolved && !rt_unresolved && lt != rt` and not both numeric.
//! Since this is STRUCTURAL `ArenaTypeKind` equality (`lt != rt`), the F01
//! hypothesis is that two occurrences of the same variable's *parameterized*
//! Result/Option type compare UNEQUAL (per-occurrence TypeId identity), so the
//! branch spuriously rejects a same-type comparison. Struct equality works
//! (e3_c14 passes) because structs store a stable SymbolId+fields value.
//!
//! This file is a DISCOVERY instrument: it runs `shahin::check()` per probe and
//! prints PASS/REJECT plus the emitted error text. It does NOT hard-assert on
//! uncertain cases (the pipeline currently has the F01 bug). Mismatches to the
//! documented oracle are printed so the coordinator/lead can classify them.
//!
//! Each probe carries:
//!   expect_ok   : the ORACLE we derived (1) from the F01 gate intent +
//!                 struct same-type precedent + legacy accepts-all-comparisons
//!                 (semantic/mod.rs:5133-5136), or (2) from the structural
//!                 rule (different types -> reject).
//!   note        : the derived contract + oracle justification.
//!
//! Oracle legend:
//!   * Same nominal type, `==`/`!=`              -> expect_ok = true
//!       (F01 gate intent; e3_c14 struct precedent; legacy accepts).
//!   * Different types (composite vs composite,
//!     composite vs primitive, different generic args) -> expect_ok = false
//!       (the branch requires lt == rt).
//!   * Ordering `<`/`>`/`<=`/`>=` on composite   -> UNCERTAIN (structurally the
//!       branch treats them identically to ==; semantically ordering Result is
//!       questionable). Flagged, not counted.
//!   * Unknown-typed operands                    -> expect_ok = true
//!       (unresolved operands are skipped by the branch).

struct Probe {
    name: &'static str,
    src: &'static str,
    expect_ok: bool,
    note: &'static str,
}

fn probe_label(p: &Probe, actual_ok: bool, err: &str) -> String {
    let verdict = if actual_ok { "PASS" } else { "REJECT" };
    let match_kind = if p.expect_ok == actual_ok {
        "match".to_string()
    } else if actual_ok {
        "ACCEPT_INVALID".to_string()
    } else {
        "REJECT_VALID".to_string()
    };
    let err_part = if err.is_empty() {
        String::new()
    } else {
        format!("errors={} {}", err, "|")
    };
    format!(
        "[{}] {} — {}  (expect_ok={}, {} | {})",
        verdict, p.name, match_kind, p.expect_ok, p.note, err_part
    )
}

// ────────────────────────────────────────────────────────────────
// CAT-A: Same-type Result equality — the F01 gate itself
// Oracle: TRUE (F01 gate intent; same nominal type -> valid)
// ────────────────────────────────────────────────────────────────

const A_RESULT_EQ: &[Probe] = &[
    Probe {
        name: "a1_result_eq_same_type",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
        expect_ok: true,
        note: "F01 EXACT gate. Oracle=TRUE per test intent + struct precedent + legacy accepts-all. CURRENT pipeline REJECTS -> this is the bug being characterized.",
    },
    Probe {
        name: "a2_result_ne_same_type",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر != ر; ارجع 0 }",
        expect_ok: true,
        note: "!= same-type Result. Oracle=TRUE (same branch, same nominal type).",
    },
    Probe {
        name: "a3_two_vars_same_result_type",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير ص = قدِّر(2); متغير س = ر == ص; ارجع 0 }",
        expect_ok: true,
        note: "TWO separate variables, both نتيجه<عدد، نص>. If REJECTED, the bug is per-instantiation/identity (true surgical probe for the structural-identity hypothesis), not merely same-symbol.",
    },
    Probe {
        name: "a4_result_over_nested",
        src: "دالة ظرف(x: عدد) -> نتيجه<نتيجه<عدد، نص>، نص> { نجاح(نجاح(x)) } دالة main() -> عدد { متغير ر = ظرف(1); متغير س = ر == ر; ارجع 0 }",
        expect_ok: true,
        note: "Nested Result<Result<Number,Str>,Str> same-type equality. Oracle=TRUE (same nominal type).",
    },
];

// ────────────────────────────────────────────────────────────────
// CAT-B: Result vs other types — must be rejected
// Oracle: FALSE (different nominal types -> branch rejects)
// ────────────────────────────────────────────────────────────────

const B_RESULT_DIFF: &[Probe] = &[
    Probe {
        name: "b1_result_swapped_generic_args",
        src: "دالة نجح1(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة نجح2(x: نص) -> نتيجه<نص، عدد> { نجاح(x) } دالة main() -> عدد { متغير أ = نجح1(1); متغير ب = نجح2(\"نص\"); متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "نتيجه<عدد،نص> == نتيجه<نص،عدد> — SAME enum, DIFFERENT type args. Oracle per F01 intent = FALSE (nominal parameterization differs; <== mission-required probe>). If ACCEPTED, arena ignores generic args entirely.",
    },
    Probe {
        name: "b1b_result_vs_plain_num",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == 1; ارجع 0 }",
        expect_ok: false,
        note: "Result == Number. Oracle=FALSE (different types).",
    },
    Probe {
        name: "b2_result_vs_str",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == \"نص\"; ارجع 0 }",
        expect_ok: false,
        note: "Result == Str. Oracle=FALSE.",
    },
];

// ────────────────────────────────────────────────────────────────
// CAT-C: Optional type equality (sibling e3_c5 expects REJECT)
// Oracle per F01 intent + struct precedent = TRUE, but e3_c5_option_eq_rejected
// currently expects FALSE. Flag explicitly as a policy conflict.
// ────────────────────────────────────────────────────────────────

const C_OPTION_EQ: &[Probe] = &[
    Probe {
        name: "c1_option_eq_same_type",
        src: "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ == خ; ارجع 0 }",
        expect_ok: true,
        note: "CONFLICT: same-type Optional==Optional. e3_c5_option_eq_rejected (passing) expects REJECT; F01 intent + struct precedent say ACCEPT. Results here discriminate which contract the arena honors.",
    },
    Probe {
        name: "c2_two_vars_same_option_type",
        src: "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير ص = جرب(); متغير س = خ == ص; ارجع 0 }",
        expect_ok: true,
        note: "Two variables, both خيار<عدد>. If REJECTED, strengthens per-instantiation identity bug.",
    },
];

// ────────────────────────────────────────────────────────────────
// CAT-D: User-defined enum / struct equality — controls
// Oracle: enum same-type ACCEPT (like struct e3_c14). Different variant ACCEPT.
// ────────────────────────────────────────────────────────────────

const D_ENUM_STRUCT: &[Probe] = &[
    Probe {
        name: "d1_struct_eq_same_type",
        src: "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = نقطة { ص: 3، ع: 4 }; متغير ج = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "e3_c14 control — KNOWN PASS (structural identity holds for structs).",
    },
    Probe {
        name: "d2_enum_eq_same_type",
        src: "نوع لون { احمر، اخضر } دالة main() -> عدد { متغير أ = لون::احمر; متغير ب = لون::اخضر; متغير ج = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "User enum, same nominal type, different variants. Oracle=TRUE (nominal equality). If REJECTED -> arena treats enum payload/variant identity non-canonically too.",
    },
    Probe {
        name: "d3_enum_eq_diff_type",
        src: "نوع لون { احمر، اخضر } نوع شكل { دائرة، مربع } دالة main() -> عدد { متغير أ = لون::احمر; متغير ب = شكل::دائرة; متغير ج = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "Different enum types. Oracle=FALSE.",
    },
];

// ────────────────────────────────────────────────────────────────
// CAT-E: Unknown-typed / borderline operands
// Oracle: TRUE (unresolved operands skipped by branch). Print-only where unsure.
// ────────────────────────────────────────────────────────────────

const E_UNKNOWN: &[Probe] = &[
    Probe {
        name: "e1_unknown==unknown",
        src: "دالة م() -> عدد { متغير س = فارغ == فارغ; ارجع 0 }",
        expect_ok: true,
        note: "UNCERTAIN: فارغ (null) is typed Pointer(Void) by arena, not Unknown. If REJECTED, arena compares two Pointer(Void) structurally (should be equal).",
    },
    Probe {
        name: "e2_ordering_same_type_result",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر < ر; ارجع 0 }",
        expect_ok: false,
        note: "UNCERTAIN(ordering): branch structurally treats < same as ==. Under F01-fixed structural equality this would ACCEPT. Semantically ordering Result is questionable. Oracle recorded as REJECT per composite-ordering semantics; flagged UNCERTAIN (not counted).",
    },
    Probe {
        name: "e3_ordering_same_type_struct",
        src: "هيكل نقطة { ص: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1 }; متغير ب = نقطة { ص: 2 }; متغير ج = أ < ب; ارجع 0 }",
        expect_ok: false,
        note: "UNCERTAIN(ordering): struct < struct. If ACCEPTED, arena's same-type rule permits ordering on composites (questionable but current code path).",
    },
];

fn run_audit() {
    let sections: &[(&str, &[Probe])] = &[
        ("A_RESULT_EQ", A_RESULT_EQ),
        ("B_RESULT_DIFF", B_RESULT_DIFF),
        ("C_OPTION_EQ", C_OPTION_EQ),
        ("D_ENUM_STRUCT", D_ENUM_STRUCT),
        ("E_UNKNOWN", E_UNKNOWN),
    ];
    let mut total = 0;
    let mut green = 0;
    let mut findings: Vec<String> = Vec::new();
    let mut mismatches: Vec<String> = Vec::new();
    let mut uncertain: Vec<String> = Vec::new();
    for (label, probes) in sections {
        for p in *probes {
            total += 1;
            let (ok, err) = match shahin::check(p.src) {
                Ok(_) => (true, String::new()),
                Err(e) => (false, e.join("; ")),
            };
            let is_uncertain = p.note.starts_with("UNCERTAIN");
            let line = probe_label(p, ok, &err);
            if is_uncertain {
                uncertain.push(format!(
                    "  [{}] {} — printed only ({})",
                    label, p.name, p.note
                ));
                eprintln!("{}", line);
                continue;
            }
            if p.expect_ok == ok {
                green += 1;
                if line.contains("CONFLICT") || p.note.contains("F01") {
                    findings.push(format!("  [{}] {}", label, line));
                }
            } else {
                let kind = if ok { "ACCEPT_INVALID" } else { "REJECT_VALID" };
                mismatches.push(format!("  [{}] {} — {} ({})", label, p.name, kind, p.note));
                findings.push(format!("  [{}] {}", label, line));
            }
        }
    }
    eprintln!(
        "===== SH-AUDIT-E3-F01 (TEAM 1): {}/{} matched (uncertain excluded) =====",
        green,
        total - uncertain.len()
    );
    eprintln!("--- FINDINGS ---");
    for f in &findings {
        eprintln!("{}", f);
    }
    if !mismatches.is_empty() {
        eprintln!("--- ORACLE MISMATCHES ---");
        for m in &mismatches {
            eprintln!("{}", m);
        }
    }
    if !uncertain.is_empty() {
        eprintln!("--- UNCERTAIN (printed, not counted) ---");
        for u in &uncertain {
            eprintln!("{}", u);
        }
    }
}

#[test]
fn sh_audit_e3_f01_team1() {
    run_audit();
}
