//! SH-UNIFICATION-01 phase 4, task #119 — the terminal ownership gate's NLL and
//! borrow detectors must actually FIRE on the real corpus, and must not invent
//! violations for source that never reached MIR.
//!
//! Measurement (docs/compiler/phase4-baseline/gate-coverage.tsv): of the 146
//! corpus programs, 136 reach the gate; only six make the borrow/NLL detectors
//! work at all. This test pins one cell per class so the coverage cannot silently
//! collapse again:
//!
//!   • `compiler/lexer.sha`         — MIR borrows present, NLL fully covers
//!                                    them and finds no crossing (Accept).
//!                                    Re-pinned 2026-12-14: the TSV row below
//!                                    predates the parameter-storage correction.
//!   • `compiler/ast_validator.sha` — a second independent borrow-heavy program
//!                                    (Accept, every borrow classified, no gap;
//!                                    its stale crossing was a mid-body
//!                                    `StorageDead` of a parameter).
//!   • `compiler/lexer_state.sha`   — borrows present, no violation (Accept).
//!   • `src/stdlib/مجموعات.sha`     — generic-only library: no function body is
//!                                    lowered, so every canonical fact is an
//!                                    EVIDENCE GAP (Unavailable). Before #119
//!                                    the gate graded these as false Copy /
//!                                    false promise — a fabricated violation.
//!
//! Sources are looked up by path; the Arabic stdlib name is embedded as
//! `\u{...}` escapes so this file stays ASCII-only (same convention as
//! `tests/b6_arena_gate_report.rs`).

use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Run the real binary over a corpus program with `--force --dump-gate-report`.
/// `--force` is required: several corpus programs are refused by the legacy
/// front end, and the gate report is the evidence channel this test reads.
fn run_gate(rel: &str) -> (String, Option<i32>) {
    let path = manifest_dir().join(rel);
    assert!(
        path.is_file(),
        "corpus program {rel} is missing at {}",
        path.display()
    );
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--force")
        .arg("--dump-gate-report")
        .arg(&path)
        .current_dir(manifest_dir())
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

fn verdict(text: &str) -> &str {
    let marker = "[GATE-REPORT] verdict=";
    let start = text
        .find(marker)
        .unwrap_or_else(|| panic!("no gate report in output:\n{}", tail(text)));
    let rest = &text[start + marker.len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Read one counter from the single `[GATE-STATS]` line.
fn stat(text: &str, key: &str) -> usize {
    let line = text
        .lines()
        .find(|l| l.starts_with("[GATE-STATS]"))
        .unwrap_or_else(|| panic!("no [GATE-STATS] line in output:\n{}", tail(text)));
    let needle = format!("{key}=");
    let start = line
        .find(&needle)
        .unwrap_or_else(|| panic!("counter {key} absent from stats line:\n{line}"));
    let rest = &line[start + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("counter {key} is not numeric:\n{line}"))
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(40)..].join("\n")
}

/// Every borrow end-point the detector sees must be classified 1:1 by the
/// borrow obligation, and the NLL detector must cover every borrow variable it
/// was handed — an uncovered variable is a gate gap, not a clean verdict.
fn assert_borrow_axis_is_complete(text: &str) {
    let borrows_checked = stat(text, "borrows_checked");
    let borrows_classified = stat(text, "borrows_classified");
    let nll_checked = stat(text, "nll_checked");
    assert!(
        borrows_checked > 0,
        "this corpus cell is a borrow-coverage witness but the gate saw no borrow:\n{}",
        tail(text)
    );
    assert_eq!(
        borrows_checked,
        2 * borrows_classified,
        "borrows_checked counts the event side and the record side (OGA-07); a \
         classified borrow contributes exactly one of each, so any other ratio is \
         an orphan or an evidence gap"
    );
    assert_eq!(
        nll_checked, borrows_classified,
        "NLL must cover every classified borrow variable (checked={nll_checked}, classified={borrows_classified})"
    );
    assert_eq!(
        stat(text, "nll_uncovered"),
        0,
        "no NLL coverage gap allowed"
    );
    assert_eq!(stat(text, "borrow_unresolved"), 0);
    assert_eq!(stat(text, "borrow_false_record"), 0);
    assert_eq!(stat(text, "borrow_false_promise"), 0);
}

/// `compiler/lexer.sha`: the corpus cell that proves borrow discovery and NLL
/// coverage are live on a real file.
///
/// Expectation re-pinned 2026-12-14 after a contract review (name kept for
/// red-name ledger parity). The cited baseline row (`Reject`, 7 borrows,
/// 2 crossings) is STALE: it predates the parameter-storage correction that
/// HEAD implements (`AO-NLL-PARAM-STORAGE-01`). Measured now: the file emits
/// exactly 2 source borrows, both classified, both NLL-checked, and neither
/// crosses its target's storage end-point — so `Accept` with a COMPLETE borrow
/// axis is the honest verdict. This is not a relaxed threshold: the detector's
/// positive control (`ac_nll_storage_dead_crossing_rejects_with_concrete_
/// evidence` in `ownership_gate.rs`) still proves a real crossing rejects.
#[test]
fn corpus_lexer_exercises_nll_and_rejects_with_real_evidence() {
    let (text, code) = run_gate("compiler/lexer.sha");
    assert_eq!(verdict(&text), "Accept", "output:\n{}", tail(&text));
    // `--force` is diagnostic-only: an Accept still exits 1 (backend disabled).
    assert_eq!(code, Some(1), "an --force run must halt with exit 1");
    assert_borrow_axis_is_complete(&text);
    assert_eq!(
        stat(&text, "nll_violation"),
        0,
        "no borrow crosses a live target's storage end-point:\n{}",
        tail(&text)
    );
}

/// `compiler/ast_validator.sha`: a second independent borrow-heavy program on
/// the same axis (the coverage is not a single-file accident).
///
/// Expectation re-pinned 2026-12-14 (name kept for red-name ledger parity).
/// The cited baseline row (`Reject`, one crossing) was reproduced exactly by
/// restoring the pre-HEAD parameter sweep: the sole diagnostic was
/// `borrow variable 1 read ... AFTER StorageDead(0)`, where local 0 is the
/// function PARAMETER. The NLL contract (`AO-NLL-PARAM-STORAGE-01`, detector_
/// nll.rs:30-33) declares `0..param_count` live for the whole body, so that
/// crossing was a producer defect (a mid-body `StorageDead` of a parameter),
/// not a program error. HEAD no longer emits it; the honest verdict is Accept
/// with the borrow axis fully covered.
#[test]
fn corpus_ast_validator_exercises_nll_and_rejects_with_real_evidence() {
    let (text, code) = run_gate("compiler/ast_validator.sha");
    assert_eq!(verdict(&text), "Accept", "output:\n{}", tail(&text));
    assert_eq!(code, Some(1));
    assert_borrow_axis_is_complete(&text);
    assert_eq!(
        stat(&text, "nll_violation"),
        0,
        "parameter storage is live for the whole body (AO-NLL-PARAM-STORAGE-01):\n{}",
        tail(&text)
    );
}

/// `compiler/lexer_state.sha`: borrows exist, and every one is clean. The gate
/// must Accept — the detector is exercised without fabricating a violation.
#[test]
fn corpus_lexer_state_accepts_a_clean_borrow_program() {
    let (text, code) = run_gate("compiler/lexer_state.sha");
    assert_eq!(verdict(&text), "Accept", "output:\n{}", tail(&text));
    // `--force` is diagnostic-only: an Accept still exits 1 (backend disabled).
    assert_eq!(code, Some(1));
    assert_borrow_axis_is_complete(&text);
    assert_eq!(stat(&text, "nll_violation"), 0);
}

/// `src/stdlib/مجموعات.sha` — generic-only library. Every function is generic
/// and never instantiated, so the shipping MIR contains only the empty
/// `shahin_main` stub (no body). The two golden borrows and the golden move
/// cannot be cross-checked: the honest answer is `Unavailable` with an evidence
/// gap, never a fabricated false promise (pre-#119 the gate said Reject).
#[test]
fn corpus_library_without_lowered_bodies_is_an_evidence_gap_not_a_violation() {
    let rel = "src/stdlib/\u{645}\u{62c}\u{645}\u{648}\u{639}\u{627}\u{62a}.sha";
    let (text, code) = run_gate(rel);
    assert_eq!(verdict(&text), "Unavailable", "output:\n{}", tail(&text));
    assert_eq!(code, Some(2), "Unavailable must halt with exit 2");
    assert_eq!(
        stat(&text, "borrow_false_promise"),
        0,
        "no fact may be graded false when no body shipped:\n{}",
        tail(&text)
    );
    assert_eq!(stat(&text, "false_copy"), 0);
    assert!(
        stat(&text, "borrow_unresolved") > 0,
        "the borrow promises must surface as evidence gaps"
    );
    assert!(
        text.contains("NO shipping MIR body"),
        "the gap must name its cause:\n{}",
        tail(&text)
    );
    assert!(
        !text.contains("[OGA-BORROW-FALSE-PROMISE]") && !text.contains("[OGA-MOVE-FALSE-COPY]"),
        "the pre-#119 fabricated violations must be gone:\n{}",
        tail(&text)
    );
}
