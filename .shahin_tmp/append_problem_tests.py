# -*- coding: utf-8 -*-
"""Append the diagnostics tests to the IDE backend."""
import io

P = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
text = io.open(P, encoding="utf-8").read()

MODULE = r'''
#[cfg(test)]
mod problem_tests {
    //! The problems panel reads the compiler's log, so these tests are the
    //! contract for what it may and may not claim. The two fixtures are real
    //! bytes from `target/debug/shahin.exe` on the same program; the synthetic
    //! logs are shapes the compiler is known to print that the fixtures do not
    //! happen to cover.

    use super::extract_problems;

    const LEGACY_E20001: &str = include_str!("../tests/fixtures/legacy_e20001.log");
    const ARENA_BLOCK: &str = include_str!("../tests/fixtures/arena_error_block.log");
    const HELLO_OK: &str = include_str!("../tests/fixtures/real_program_hello.log");

    #[test]
    fn a_legacy_report_line_keeps_its_code_and_its_words() {
        let report = extract_problems(LEGACY_E20001);
        assert!(report.recognised, "a `[errorE20001]` line is a diagnostic block");
        assert_eq!(
            report.problems.len(),
            1,
            "one report line is one problem, got {:?}",
            report.problems.iter().map(|p| &p.message).collect::<Vec<_>>()
        );
        let problem = &report.problems[0];
        assert_eq!(problem.code.as_deref(), Some("E20001"));
        assert_eq!(problem.severity, "error");
        assert_eq!(problem.origin, "report-line");
        // Byte for byte, in Arabic, without the bracket token the UI renders separately.
        assert_eq!(problem.message, "المتغير 'كلب' غير معرّف");
        assert_eq!(problem.occurrences, 1);
    }

    #[test]
    fn the_one_to_one_coordinate_is_kept_but_never_trusted() {
        // DEBT-E2E-06: this compiler prints `--> file:1:1` for an error that is
        // on line 2. Keeping the number is honest; using it as a location is not.
        let report = extract_problems(LEGACY_E20001);
        let problem = &report.problems[0];
        assert_eq!(problem.line, Some(1));
        assert_eq!(problem.column, Some(1));
        assert!(
            problem.position_is_fallback,
            "1:1 on an error the compiler placed on line 2 must not be drawn as a location"
        );
    }

    #[test]
    fn a_coordinate_that_is_not_the_fallback_is_trusted() {
        // The same code path with a real position: nothing here is hardcoded to
        // distrust, so a compiler build that reports spans correctly is decorated
        // correctly without an IDE change.
        let log = "[errorE20001] شيء\n   --> p.sha:7:4\n";
        let problem = &extract_problems(log).problems[0];
        assert_eq!(problem.line, Some(7));
        assert_eq!(problem.column, Some(4));
        assert!(!problem.position_is_fallback);
    }

    #[test]
    fn the_arena_block_gives_words_without_a_code_or_a_place() {
        // DEBT-E2E-05, from the IDE's default path.
        let report = extract_problems(ARENA_BLOCK);
        assert!(report.recognised, "the `(Arena):` banner is a diagnostic block");
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        let problem = &report.problems[0];
        assert_eq!(problem.code, None, "the arena path prints no error code at all");
        assert_eq!(problem.line, None);
        assert_eq!(problem.column, None);
        assert!(!problem.position_is_fallback);
        assert_eq!(problem.origin, "arena-block");
        assert_eq!(problem.message, "متغير غير معرّف: كلب");
    }

    #[test]
    fn a_garbled_bullet_is_not_offered_as_a_statement_about_the_program() {
        // The KPI block right above the arena report uses the same `- ` shape in
        // double-encoded Arabic. It is the compiler's own text, so it is counted.
        let log = "❌ أخطاء التحليل الدلالي (Arena):\n\
                   - متغير غير معرّف: كلب\n\
                   - Ø¹Ø¯Ø¯ Ø§Ù„Ø¬Ù…Ù„: 1\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].message, "متغير غير معرّف: كلب");
        assert_eq!(report.internal_noise, 1);
    }

    #[test]
    fn library_authority_noise_is_counted_instead_of_listing_hundreds_of_lines() {
        let log = "[UNSUPPORTED: new engine does not extract this fact] fn:اطبع\n\
                   [UNSUPPORTED: new engine does not extract this fact] trait:حذف:نص\n\
                   [UNCLASSIFIED: engines disagree on this fact — requires classification] fn:الرئيسي\n\
                   [errorE20001] المتغير 'كلب' غير معرّف\n   --> p.sha:1:1\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.internal_noise, 3);
    }

    #[test]
    fn repeated_identical_words_collapse_into_one_problem_with_a_count() {
        let log = "❌ أخطاء التحليل الدلالي (Arena):\n\
                   - متغير غير معرّف: كلب\n\
                   - متغير غير معرّف: كلب\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].occurrences, 2);
    }

    #[test]
    fn a_gate_rejection_is_a_problem_carrying_the_gates_own_code() {
        // The ownership gate's line, as recorded in the sweep register.
        let log = "[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed \
                   reason=authority-grade UAM: 2 emitted Move end-point(s)\n";
        let report = extract_problems(log);
        assert!(report.recognised);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].code.as_deref(), Some("OGA-UAM"));
        assert_eq!(report.problems[0].origin, "gate");
        assert_eq!(report.problems[0].line, None);
        assert!(report.problems[0].message.contains("use-after-move"));
    }

    #[test]
    fn a_gate_line_that_reports_no_failure_is_noise() {
        let log = "[GATE-OBL] code=OGA-UAM name=use-after-move status=Passed reason=ok\n";
        let report = extract_problems(log);
        assert!(report.problems.is_empty());
        assert_eq!(report.internal_noise, 1);
    }

    #[test]
    fn a_log_the_extractor_cannot_read_is_not_reported_as_a_clean_program() {
        // The distinction the panel depends on: empty list plus `recognised ==
        // false` means "nothing was read", which is not "nothing is wrong".
        let report = extract_problems("some banner\nand nothing else\n");
        assert!(report.problems.is_empty());
        assert!(
            !report.recognised,
            "an unreadable failure must never reach the UI as an empty problem list"
        );
    }

    #[test]
    fn a_successful_log_produces_no_problems() {
        let report = extract_problems(HELLO_OK);
        assert!(
            report.problems.is_empty(),
            "a run that succeeded must not invent problems: {:?}",
            report.problems
        );
    }
}
'''

anchor = "\n#[cfg(test)]\nmod live_run_tests {"
assert text.count(anchor) == 1, text.count(anchor)
text = text.replace(anchor, "\n" + MODULE.rstrip("\n") + anchor, 1)
io.open(P, "w", encoding="utf-8", newline="\n").write(text)
print("tests appended; lines:", text.count("\n") + 1)
