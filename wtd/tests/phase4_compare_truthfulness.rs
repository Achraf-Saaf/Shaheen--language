//! SH-UNIFICATION-01 phase 4, T10 / M7 (#86) — the `--compare` monitor must be
//! truthful about what it actually ran.
//!
//! Two defects were measured on the shipped binary before this contract:
//!
//! * `.temp/phase4/fixtures/03_illegal_token.sha` — both pipelines stop at the
//!   same parser error, every section compares equal zeroes, and the harness
//!   printed `✅ ALL SECTIONS MATCH` with rc=0. Comparing zeros is not
//!   comparing a program.
//! * `.temp/phase4/fixtures/01_valid.sha` — an accepted program printed
//!   `❌ DIFFERENCES FOUND` because the legacy AST and the arena AST use
//!   different node vocabularies (`FunctionStatement` vs `FunctionDeclaration`,
//!   9 vs 11 nodes) and the two MIR producers schedule differently
//!   (4 blocks/7 instructions vs 3 blocks/4). A monitor that is permanently red
//!   on good programs is as useless as one that is permanently green.
//!
//! The repair separates the **verdict axis** (parser / semantic / terminal
//! stage) from the **evidence axis** (AST / declarations / MIR / LLVM IR), and
//! states in every report that the ownership axis was **RUN** — the harness
//! calls the arena `OwnershipPass` and folds its diagnostics into the arena
//! semantic verdict.
//!
//! Fixtures live in `tests/phase4/fixtures/`; this file stays ASCII-only (the
//! convention in `tests/b6_arena_gate_report.rs`).

use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Run the shipped binary's `--compare` route over a fixture and return
/// `(exit code, stdout+stderr)`.
fn compare(fixture: &str) -> (Option<i32>, String) {
    let path = manifest_dir().join("tests/phase4/fixtures").join(fixture);
    assert!(
        path.is_file(),
        "fixture {fixture} missing at {}",
        path.display()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--compare")
        .arg(&path)
        .current_dir(manifest_dir())
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run shahin --compare");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

/// The single machine-readable outcome token of a report.
fn outcome(text: &str) -> String {
    let marker = "[COMPARE] outcome=";
    let start = text
        .find(marker)
        .unwrap_or_else(|| panic!("no machine outcome line in:\n{}", tail(text)));
    let rest = &text[start + marker.len()..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    rest[..end].to_string()
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(45)..].join("\n")
}

/// The invariant that makes the whole repair worth having: exit 0 is reserved
/// for a genuine verdict-and-evidence match. Anything the harness prints as
/// drift, an equal failure, or a verdict split must return non-zero.
fn assert_exit_matches_outcome(code: Option<i32>, text: &str) {
    let o = outcome(text);
    if o == "MATCH" {
        assert_eq!(code, Some(0), "outcome=MATCH must exit 0:\n{}", tail(text));
    } else {
        assert_ne!(
            code,
            Some(0),
            "outcome={o} must not exit 0 — no successful comparison:\n{}",
            tail(text)
        );
    }
}

// ── T10 cell 1: an accepted program is not a difference ─────────────────

#[test]
fn t10_01_valid_program_never_claims_a_verdict_difference() {
    let (code, text) = compare("01_valid.sha");
    let o = outcome(&text);
    assert!(
        o == "MATCH" || o == "EVIDENCE-DRIFT",
        "01_valid must not be graded on the verdict axis, got outcome={o}:\n{}",
        tail(&text)
    );
    assert!(
        !text.contains("DIFFERENCES FOUND"),
        "the verdict axis agrees on 01_valid, so no DIFFERENCES headline is allowed:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("ownership: RUN"),
        "the ownership axis must be stated even on a green program:\n{}",
        tail(&text)
    );
    if o == "EVIDENCE-DRIFT" {
        assert!(
            text.contains("EVIDENCE DRIFT IN"),
            "drift must be named, not silently accepted:\n{}",
            tail(&text)
        );
        assert!(
            !text.contains("VERDICT AND EVIDENCE AGREE"),
            "a printed ❌ section can never accompany the fully-green headline:\n{}",
            tail(&text)
        );
        assert!(
            !text.contains("ALL SECTIONS MATCH"),
            "the old blanket green headline must be gone:\n{}",
            tail(&text)
        );
    }
    assert_exit_matches_outcome(code, &text);
}

// ── T10 cell 2: two equal failures are not a match ──────────────────────

#[test]
fn t10_03_identical_failure_is_reported_as_a_failure_not_a_match() {
    let (code, text) = compare("03_illegal_token.sha");
    assert_eq!(
        outcome(&text),
        "BOTH-FAILED",
        "both pipelines stop at the parser, so the report must say BOTH-FAILED:\n{}",
        tail(&text)
    );
    assert!(
        !text.to_uppercase().contains("MATCH"),
        "the word MATCH may not appear when both pipelines failed:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("BOTH PIPELINES FAILED IDENTICALLY"),
        "the headline must name the shared failure:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("stage=parser/parser"),
        "the machine line must carry the terminal stage of both sides:\n{}",
        tail(&text)
    );
    assert_eq!(
        code,
        Some(1),
        "an equal failure is not a successful comparison"
    );
}

// ── T10 cell 3: the ownership axis is declared, never implied ───────────

#[test]
fn t10_05_ownership_axis_is_declared_run() {
    let (code, text) = compare("05_use_after_move.sha");
    assert!(
        text.contains("ownership: RUN"),
        "a use-after-move program must not be allowed to imply an ownership verdict:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("ownership=RUN"),
        "the machine outcome line must carry the axis too:\n{}",
        tail(&text)
    );
    // The legacy analyzer folds a move check into its semantic error list while
    // the arena folds `OwnershipPass` diagnostics into its semantic verdict;
    // both routes now reject, so this is a shared failure, not a verdict gap.
    assert_eq!(
        outcome(&text),
        "BOTH-FAILED",
        "legacy rejects on an ownership error and the arena OwnershipPass also rejects:\n{}",
        tail(&text)
    );
    assert!(
        !text.contains("[GATE-REPORT]") && !text.contains("OGA-"),
        "no gate evidence may be printed by a harness that does not run the gate:\n{}",
        tail(&text)
    );
    assert_exit_matches_outcome(code, &text);
}

/// Control: refused ownership programs must stay equal failures at
/// `semantic/semantic`, with the arena rejection coming from `OwnershipPass`
/// diagnostics. Neither route may start accepting, and neither rejection may
/// drop to a weaker stage. Covers the field write, the partial-move whole use,
/// and the four borrow/move witnesses whose legacy diagnostics need real source
/// spans or materialized move facts in the compare harness.
#[test]
fn ownership_controls_stay_both_failed_at_semantic_semantic() {
    // (fixture, text that proves the arena error is an OwnershipPass diagnostic)
    let cases = [
        ("tests/ao_mir_holder_still_live.sha", "MutateWhileBorrowed"),
        (
            "tests/ao_projected_move_whole_use.sha",
            // "بعد نقل حقل منه" — after moving a field out of it
            "\u{628}\u{639}\u{62f} \u{646}\u{642}\u{644} \u{62d}\u{642}\u{644} \u{645}\u{646}\u{647}",
        ),
        // \u{645}\u{646}\u{642}\u{648}\u{644} \u{648}\u{644}\u{627} \u{64a}\u{645}\u{643}\u{646} \u{627}\u{633}\u{62a}\u{62e}\u{62f}\u{627}\u{645}\u{647}
        // — "... moved and cannot be used" (the arena partial-move diagnostic)
        (
            "tests/ao_projected_move_field.sha",
            "\u{645}\u{646}\u{642}\u{648}\u{644} \u{648}\u{644}\u{627} \u{64a}\u{645}\u{643}\u{646} \u{627}\u{633}\u{62a}\u{62e}\u{62f}\u{627}\u{645}\u{647}",
        ),
        ("tests/ao_mir_mut_holder_read.sha", "UseWhileBorrowed"),
        ("tests/ao_mir_p5_move_while_borrowed.sha", "UseWhileBorrowed"),
        ("tests/ao_ref_annot_same_stmt.sha", "UseWhileBorrowed"),
    ];
    for (rel, pass_marker) in cases {
        let path = manifest_dir().join(rel);
        assert!(path.is_file(), "fixture {rel} missing at {}", path.display());
        let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .arg("--compare")
            .arg(&path)
            .current_dir(manifest_dir())
            .env("TEMP", std::env::temp_dir())
            .env("TMP", std::env::temp_dir())
            .output()
            .expect("run shahin --compare");
        let code = out.status.code();
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let o = outcome(&text);
        assert_eq!(
            o, "BOTH-FAILED",
            "{rel}: both routes must refuse this program:\n{}",
            tail(&text)
        );
        let outcome_line = text
            .lines()
            .find(|l| l.starts_with("[COMPARE] outcome="))
            .unwrap_or("<missing outcome line>");
        assert!(
            outcome_line.contains("stage=semantic/semantic"),
            "{rel}: refusal stage drifted: {outcome_line}"
        );
        assert!(
            outcome_line.contains("ownership=RUN"),
            "{rel}: OwnershipPass must run for this compare:\n{}",
            tail(&text)
        );
        assert!(
            text.contains("ownership: RUN"),
            "{rel}: ownership axis must be declared RUN:\n{}",
            tail(&text)
        );
        let semantic = text
            .lines()
            .find(|l| l.starts_with("[COMPARE] semantic old="))
            .unwrap_or("<missing semantic line>");
        assert!(
            semantic.contains("old=invalid") && semantic.contains("new=invalid"),
            "{rel}: both routes must stay invalid: {semantic}"
        );
        assert!(
            text.contains("new='") && text.contains(pass_marker),
            "{rel}: the arena refusal must carry the OwnershipPass diagnostic:\n{}",
            tail(&text)
        );
        assert_ne!(
            code,
            Some(0),
            "{rel}: BOTH-FAILED must not exit 0:\n{}",
            tail(&text)
        );
        assert_exit_matches_outcome(code, &text);
    }
}

/// Run `--compare` on a path relative to the crate root (not only the
/// `tests/phase4/fixtures` directory).
fn compare_path(rel: &str) -> (Option<i32>, String) {
    let path = manifest_dir().join(rel);
    assert!(
        path.is_file(),
        "fixture {rel} missing at {}",
        path.display()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--compare")
        .arg(&path)
        .current_dir(manifest_dir())
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run shahin --compare");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

/// Control: every program the curated compare harness currently grades as
/// `BOTH-FAILED` must stay a shared failure after the legacy pipeline fix.
/// This pins the fixed span source, move/borrow fact materialization, and
/// ownership diagnostic folding against a future regression. The stage is
/// recorded per case because the parser fixture stops earlier than the
/// semantic cases.
#[test]
fn all_nine_both_failed_cases_stay_both_failed() {
    let cases = [
        ("tests/ao_mir_holder_still_live.sha", "semantic/semantic"),
        ("tests/ao_mir_mut_holder_read.sha", "semantic/semantic"),
        ("tests/ao_mir_p5_move_while_borrowed.sha", "semantic/semantic"),
        ("tests/ao_projected_move_field.sha", "semantic/semantic"),
        ("tests/ao_projected_move_whole_use.sha", "semantic/semantic"),
        ("tests/ao_ref_annot_same_stmt.sha", "semantic/semantic"),
        ("tests/parser/test_ast.sha", "semantic/semantic"),
        ("tests/phase4/fixtures/03_illegal_token.sha", "parser/parser"),
        ("tests/phase4/fixtures/05_use_after_move.sha", "semantic/semantic"),
    ];
    for (rel, stage) in cases {
        let (code, text) = compare_path(rel);
        let o = outcome(&text);
        assert_eq!(
            o, "BOTH-FAILED",
            "{rel}: both routes must refuse this program:\n{}",
            tail(&text)
        );
        let outcome_line = text
            .lines()
            .find(|l| l.starts_with("[COMPARE] outcome="))
            .unwrap_or("<missing outcome line>");
        assert!(
            outcome_line.contains(&format!("stage={stage}")),
            "{rel}: refusal stage drifted: {outcome_line}"
        );
        assert!(
            outcome_line.contains("ownership=RUN"),
            "{rel}: OwnershipPass must run for this compare:\n{}",
            tail(&text)
        );
        assert!(
            text.contains("ownership: RUN"),
            "{rel}: ownership axis must be declared RUN:\n{}",
            tail(&text)
        );
        let semantic = text
            .lines()
            .find(|l| l.starts_with("[COMPARE] semantic old="))
            .unwrap_or("<missing semantic line>");
        assert!(
            semantic.contains("old=invalid") && semantic.contains("new=invalid"),
            "{rel}: both routes must stay invalid: {semantic}"
        );
        assert_ne!(
            code,
            Some(0),
            "{rel}: BOTH-FAILED must not exit 0:\n{}",
            tail(&text)
        );
        assert_exit_matches_outcome(code, &text);
    }
}

// ── T10 cell 4: the same report drives both readers ────────────────────

#[test]
fn t10_printed_headline_and_machine_line_describe_the_same_verdict() {
    for fixture in [
        "01_valid.sha",
        "03_illegal_token.sha",
        "05_use_after_move.sha",
    ] {
        let (code, text) = compare(fixture);
        let o = outcome(&text);
        let headline = match o.as_str() {
            "MATCH" => "VERDICT AND EVIDENCE AGREE",
            "EVIDENCE-DRIFT" => "VERDICT AXIS AGREES",
            "BOTH-FAILED" => "NO SUCCESSFUL COMPARISON",
            "VERDICT-DIFF" => "VERDICT DIFFERENCES FOUND",
            other => panic!("unknown outcome token {other} in {fixture}"),
        };
        assert!(
            text.contains(headline),
            "{fixture}: outcome={o} must print the headline {headline:?}:\n{}",
            tail(&text)
        );
        assert_exit_matches_outcome(code, &text);
    }
}

// Ensure the six nested if/while body-block fixtures keep AST evidence drift.
// A function-body-only skip must not collapse into skip-all.
#[test]
fn nested_block_fixtures_keep_ast_evidence_drift() {
    let cases = [
        "tests/basics/test_if.sha",
        "tests/basics/test_if_func.sha",
        "tests/basics/test_if_simple.sha",
        "tests/basics/test_while.sha",
        "tests/basics/test_while_simple.sha",
        "tests/phase4/fixtures/01_valid.sha",
    ];
    for rel in cases {
        let (code, text) = compare_path(rel);
        let o = outcome(&text);
        assert_eq!(
            o, "EVIDENCE-DRIFT",
            "{rel}: outcome drifted: {o}:\n{}",
            tail(&text)
        );
        let outcome_line = text
            .lines()
            .find(|l| l.starts_with("[COMPARE] outcome="))
            .unwrap_or("<missing outcome line>");
        assert!(
            outcome_line.contains("evidence-drift=") && outcome_line.contains("AST"),
            "{rel}: AST evidence drift missing: {outcome_line}"
        );
        assert_exit_matches_outcome(code, &text);
    }
}
