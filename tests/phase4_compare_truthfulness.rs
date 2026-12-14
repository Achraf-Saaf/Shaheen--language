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
//! states in every report that the ownership chain was **NOT RUN** — the
//! harness never called `OwnershipPass`, and a MATCH on these axes says nothing
//! about ownership safety.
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
        .env("TEMP", "A:\\wtd\\test-tmp")
        .env("TMP", "A:\\wtd\\test-tmp")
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
        text.contains("ownership: NOT RUN"),
        "the unrun axis must be stated even on a green program:\n{}",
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
fn t10_05_ownership_axis_is_declared_not_run() {
    let (code, text) = compare("05_use_after_move.sha");
    assert!(
        text.contains("ownership: NOT RUN"),
        "a use-after-move program must not be allowed to imply an ownership verdict:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("ownership=NOT_RUN"),
        "the machine outcome line must carry the axis too:\n{}",
        tail(&text)
    );
    // The legacy analyzer folds a move check into its semantic error list while
    // the arena defers ownership to `OwnershipPass`; the split therefore has a
    // named cause rather than being reported as an unexplained verdict gap.
    assert_eq!(
        outcome(&text),
        "VERDICT-DIFF",
        "legacy rejects on an ownership error, the arena cannot answer without the pass:\n{}",
        tail(&text)
    );
    assert!(
        text.contains("attribution=OWNERSHIP-NOT-RUN"),
        "the ownership-shaped semantic split must be attributed:\n{}",
        tail(&text)
    );
    assert!(
        !text.contains("[GATE-REPORT]") && !text.contains("OGA-"),
        "no gate evidence may be printed by a harness that does not run the gate:\n{}",
        tail(&text)
    );
    assert_exit_matches_outcome(code, &text);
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
