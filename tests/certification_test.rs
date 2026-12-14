//! # Cross-Pipeline Certification Tests (E1)
//!
//! Certifies that Old and Arena pipelines produce equivalent output
//! across all stages: Parser → Semantic → MIR → LLVM → Runtime.
//!
//! Critical stages (Parser, Semantic) must match for the core language.
//! Known differences in semantic error messages are tracked as informational.
//! MIR/LLVM alignment is tracked as progress toward Arena becoming the default.

use shahin::certification;

const CRITICAL: &[certification::Stage] =
    &[certification::Stage::Parser, certification::Stage::Semantic];

/// Programs known to have semantic differences (different error messages/coverage)
/// These are tracked but do NOT block CI.
const KNOWN_SEMANTIC_DIFFERENCES: &[&str] = &[
    "method_call", // Arena semantic doesn't resolve `ذات` as struct reference
    "trait_impl",  // Arena semantic doesn't parse trait syntax identically
    "not_prefix",  // Error message format differs between Old and Arena
];

/// Core programs that MUST pass critical stages
const CORE_PROGRAMS: &[(&str, &str)] = &[
    ("empty_fn", "دالة foo() { }"),
    ("return_42", "دالة foo() -> عدد { أعد 42; }"),
    ("let_var", "دالة foo() { متغير س = 5; }"),
    ("let_number", "دالة foo() { متغير س = 42; }"),
    ("binary_add", "دالة foo() { متغير س = 1 + 2; }"),
    ("binary_mul", "دالة foo() { متغير س = 3 * 7; }"),
    ("binary_sub", "دالة foo() { متغير س = 10 - 4; }"),
    ("binary_div", "دالة foo() { متغير س = 20 / 5; }"),
    ("if_stmt", "دالة foo() { متغير س = 1; إذا (س == 1) { متغير ص = 2; } }"),
    ("if_else", "دالة foo() { متغير س = 1; إذا (س == 1) { متغير ص = 2; } وإلا { متغير ع = 3; } }"),
    ("while_loop", "دالة main() { بينما (خطأ) { } }"),
    ("for_loop", "دالة foo() { لكل س من 1 إلى 5 { متغير ص = س; } }"),
    ("struct_def", "هيكل نقطة { س: عدد }\nدالة foo() { متغير ن = نقطة { س: 1 }; }"),
    ("struct_field", "هيكل نقطة { س: عدد, ص: عدد, }\nدالة foo() { متغير ن = نقطة { س: 1, ص: 2 }; متغير س = ن.س; }"),
    ("main_func", "دالة main() { }"),
    ("main_return", "دالة main() -> عدد { أعد 42; }"),
    ("neg_prefix", "دالة foo() { متغير س = -5; }"),
    ("multiple_fns", "دالة foo() { } دالة bar() { }"),
    ("complex_expr", "دالة foo() { متغير س = 1 + 2 * 3 - 4 / 5; }"),
    ("assignment", "دالة foo() { متغير س = 1; س = س + 1; }"),
    ("let_bool", "دالة foo() { متغير س = صحيح; }"),
];

/// Programs that exercise advanced features (known semantic differences OK for now)
const EXTENDED_PROGRAMS: &[(&str, &str)] = &[
    ("method_call", "هيكل نقطة { س: عدد, }\nدالة نقطة#احسب(ذات) { }\nدالة foo() { متغير ن = نقطة { س: 1 }; ن.احسب(); }"),
    ("trait_impl", "سمة قابل_للطباعة { دالة اطبع(ذات); }\nهيكل نقطة { }\nتطبيق قابل_للطباعة لـ نقطة { دالة اطبع(ذات) { } }"),
    ("not_prefix", "دالة foo() { متغير س = !1; }"),
];

fn check_critical(report: &certification::CertificationReport) {
    let is_known = KNOWN_SEMANTIC_DIFFERENCES.contains(&report.source_name.as_str());
    if is_known {
        // Track but don't block
        if !report.critical_match {
            eprintln!(
                "[INFO] Known semantic difference in '{}' — see E1 tracking",
                report.source_name
            );
        }
    } else {
        assert!(
            report.critical_match,
            "CRITICAL FAILURE: Parser/Semantic mismatch for '{}': {:?}",
            report.source_name, report.layer_localization
        );
    }
}

fn run_programs(programs: &[(&str, &str)]) -> certification::CertificationSuite {
    let mut suite = certification::CertificationSuite::new();
    for (name, source) in programs {
        suite.certify(source, name);
    }
    suite
}

fn print_summary(suite: &certification::CertificationSuite, label: &str) {
    let total = suite.reports.len();
    let critical_pass = suite.reports.iter().filter(|r| r.critical_match).count();
    let overall_pass = suite.total_passed();
    let mir_pass = suite
        .reports
        .iter()
        .filter(|r| {
            r.stages
                .iter()
                .find(|s| matches!(s.stage, certification::Stage::MIR))
                .map(|s| s.matched)
                .unwrap_or(false)
        })
        .count();
    let llvm_pass = suite
        .reports
        .iter()
        .filter(|r| {
            r.stages
                .iter()
                .find(|s| matches!(s.stage, certification::Stage::LLVM))
                .map(|s| s.matched)
                .unwrap_or(false)
        })
        .count();

    println!("\n── {} ──", label);
    println!("   Critical (Parser+Semantic): {}/{}", critical_pass, total);
    println!("   Full (all stages):           {}/{}", overall_pass, total);
    println!("   MIR identical:               {}/{}", mir_pass, total);
    println!("   LLVM IR identical:           {}/{}", llvm_pass, total);

    for r in &suite.reports {
        if !r.critical_match {
            println!(
                "   [SEMANTIC] '{}' — {:?}",
                r.source_name, r.layer_localization
            );
        } else if !r.overall {
            let first = r.stages.iter().find(|s| !s.matched);
            if let Some(s) = first {
                println!(
                    "   [PROGRESS] '{}' — {} stage differs",
                    r.source_name,
                    s.stage.label()
                );
            }
        }
    }
}

#[doc = "spec: SPEC-001,SPEC-002,SPEC-003,SPEC-004,SPEC-005,SPEC-006"]
#[test]
fn test_certify_core_programs() {
    let suite = run_programs(CORE_PROGRAMS);
    for report in &suite.reports {
        check_critical(&report);
    }
    print_summary(&suite, "Core Programs");
}

#[doc = "spec: SPEC-006,SPEC-014,SPEC-004"]
#[test]
fn test_certify_extended_programs() {
    let suite = run_programs(EXTENDED_PROGRAMS);
    for report in &suite.reports {
        check_critical(&report);
        if !report.overall && report.critical_match {
            let first = report.stages.iter().find(|s| !s.matched);
            if let Some(s) = first {
                eprintln!(
                    "[PROGRESS] '{}' — {} stage differs",
                    report.source_name,
                    s.stage.label()
                );
            }
        }
    }
    print_summary(&suite, "Extended Programs");
}

#[doc = "spec: SPEC-002"]
#[test]
fn test_certify_empty_fn() {
    let report = certification::certify_source("دالة foo() { }", "empty_fn");
    check_critical(&report);
}

#[doc = "spec: SPEC-002,SPEC-003"]
#[test]
fn test_certify_return_42() {
    let report = certification::certify_source("دالة foo() -> عدد { أعد 42; }", "return_42");
    check_critical(&report);
}

#[doc = "spec: SPEC-001"]
#[test]
fn test_certify_let_number() {
    let report = certification::certify_source("دالة foo() { متغير س = 42; }", "let_number");
    check_critical(&report);
}

#[doc = "spec: SPEC-003"]
#[test]
fn test_certify_if_else() {
    let report = certification::certify_source(
        "دالة foo() { متغير س = 1; إذا (س == 1) { متغير ص = 2; } وإلا { متغير ع = 3; } }",
        "if_else",
    );
    check_critical(&report);
}

#[doc = "spec: SPEC-005"]
#[test]
fn test_certify_for_loop() {
    let report = certification::certify_source(
        "دالة foo() { لكل س من 1 إلى 5 { متغير ص = س; } }",
        "for_loop",
    );
    check_critical(&report);
}

#[doc = "spec: SPEC-006"]
#[test]
fn test_certify_struct() {
    let report = certification::certify_source(
        "هيكل نقطة { س: عدد, }\nدالة foo() { متغير ن = نقطة { س: 1 }; }",
        "struct_literal",
    );
    check_critical(&report);
}

#[doc = "spec: SPEC-006"]
#[test]
fn test_certify_field_access() {
    let report = certification::certify_source(
        "هيكل نقطة { س: عدد, ص: عدد, }\nدالة foo() { متغير ن = نقطة { س: 1, ص: 2 }; متغير س = ن.س; }",
        "field_access"
    );
    check_critical(&report);
}

#[doc = "spec: SPEC-004"]
#[test]
fn test_certify_layer_localization() {
    // Use a program with semantic error to verify layer localization identifies Semantic stage
    let source = "دالة foo() { متغير س = !1; }";
    let report = certification::certify_source(source, "not_prefix");
    if let Some((stage, _)) = &report.layer_localization {
        assert_eq!(
            *stage,
            certification::Stage::Semantic,
            "not_prefix should fail at Semantic stage, not {:?}",
            stage
        );
    } else {
        panic!("not_prefix should have layer localization (Semantic error differs)");
    }
}
