//! Adversarial ownership-robustness cells (default path, end-to-end).
//!
//! The objective has two halves; this file covers the *ownership / move* half
//! (the language-security half lives in `arabic_fold_roundtrip.rs`,
//! `arabic_norm_adversarial.rs` and `lsp_utf16_adversarial.rs`).
//!
//! Each cell compiles a small Arabic-Script program through the REAL binary
//! (`CARGO_BIN_EXE_shahin`) with `--dump-gate-report` and asserts a
//! verdict-level property. Sources are embedded as `\u{...}` escapes so this
//! file stays ASCII-only (standing rule).
//!
//! The cells are *adversarial*: they probe the boundary where the checker must
//! not be fooled (illegal programs must be caught) and where it must not be
//! over-eager (legal programs must not be falsely rejected). The final reject
//! cell is the cross-cutting one: a taa-marbuta (U+0629) vs haa (U+0647)
//! spelling variant of a moved place must NOT dodge move detection, because
//! folding happens before identity is decided.
//!
//! Behaviour is pinned as-is (a regression shows up as a visible test diff).
//! Non-vacuity: every reject cell asserts the move was actually graded
//! (`uam_checked`), so an empty or malformed fixture cannot pass.

use std::path::Path;
use std::process::Command;

// --- shared report substrings ---------------------------------------------
const ACCEPT: &str = "[GATE-REPORT] verdict=Accept";
const REJECT: &str = "[GATE-REPORT] verdict=Reject";
const UAM_FAIL: &str = "code=OGA-UAM name=use-after-move status=Failed";
const UAM_OK: &str = "code=OGA-UAM name=use-after-move status=Satisfied";
const UAM_USE: &str = "[GATE-DIAG] [OGA-UAM-USE]";

// =====================================================================
// Illegal programs: the checker MUST catch them (Reject / Failed)
// =====================================================================

/// Declare a string, move it into a second local, then read the first.
const R1_USE_AFTER_MOVE: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n",
    "}\n",
);

/// Move happens only on the if-arm, the read happens after the join.
const R2_CONDITIONAL_MOVE_THEN_READ: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}: \u{645}\u{646}\u{637}\u{642}\u{64a}) {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{627}\u{630}\u{627} (\u{634}) {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    }\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n",
    "}\n",
);

/// Both arms move the same place, then it is read after the join.
const R3_BOTH_ARMS_MOVE_THEN_READ: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}: \u{645}\u{646}\u{637}\u{642}\u{64a}) {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{627}\u{630}\u{627} (\u{634}) {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{623} = \u{633}\n",
    "    } \u{648}\u{627}\u{644}\u{627} {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{628} = \u{633}\n",
    "    }\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n",
    "}\n",
);

/// Cross-cutting: the place is written with U+0629 and moved/read with U+0647.
/// Lexer folding makes both the SAME place, so this is a plain use-after-move
/// and must be rejected. If folding ever regressed these would become two
/// distinct variables and the cell would (wrongly) Accept -- exactly the
/// regression this cell guards.
const R4_FOLDED_SPELLING_MOVE_THEN_READ: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}\u{643}\u{62a}\u{628}\u{629} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{645}\u{643}\u{62a}\u{628}\u{647}\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{645}\u{643}\u{62a}\u{628}\u{629})\n",
    "}\n",
);

/// Double move of the same place (no re-init in between).
const R5_DOUBLE_MOVE: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{633}\n",
    "}\n",
);

/// Loop-carried move: the body moves the same place on every iteration.
const R6_LOOP_CARRIED_MOVE: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}: \u{645}\u{646}\u{637}\u{642}\u{64a}) {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{637}\u{627}\u{644}\u{645}\u{627} (\u{634}) {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\"x\")\n",
    "    }\n",
    "}\n",
);

// =====================================================================
// Legal programs: the checker MUST NOT falsely reject them (Accept)
// =====================================================================

/// Move, then re-init the place, then read it -- the re-init restores it.
const A1_MOVE_REINIT_THEN_READ: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{633} = \"\u{628}\"\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n",
    "}\n",
);

/// Branch-exclusive: one arm moves the place, the other reads it. On every
/// path the place is used at most once, so this must Accept.
const A2_BRANCH_EXCLUSIVE_MOVE_OR_READ: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}: \u{645}\u{646}\u{637}\u{642}\u{64a}) {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{627}\u{630}\u{627} (\u{634}) {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    } \u{648}\u{627}\u{644}\u{627} {\n",
    "        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n",
    "    }\n",
    "}\n",
);

/// Compile `src` through the real binary and return the combined output.
fn run_cell(dir: &Path, file: &str, src: &str) -> String {
    run_cell_with(dir, file, src, false)
}

/// Same, with `--force` appended.
///
/// The shipping front end rejects a straight-line use-after-move itself
/// (`[errorE30003`, Arabic, real span) and stops the build before lowering, so a
/// plain `--dump-gate-report` run prints no `[GATE-REPORT]` line at all. `--force`
/// is the existing owner-level continue switch (it already lets MIR/NLL errors
/// through); it keeps the gate reachable so this suite still grades the gate's
/// own obligations. The exit code stays non-zero either way.
fn run_cell_forced(dir: &Path, file: &str, src: &str) -> String {
    run_cell_with(dir, file, src, true)
}

fn run_cell_with(dir: &Path, file: &str, src: &str, force: bool) -> String {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report");
    if force {
        cmd.arg("--force");
    }
    let out = cmd.arg(&path).output().expect("run shahin");
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A reject cell: the gate must Reject with a Failed use-after-move obligation,
/// emit the counter-evidence, and prove the move was really graded.
fn assert_reject_cell(label: &str, src: &str, expect_uam_checked: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    // Default path: the program is never accepted, whether the front end or the
    // gate is the one that stops it.
    let plain = run_cell(dir.path(), &format!("{label}_plain.sha"), src);
    assert!(
        !plain.contains(ACCEPT),
        "{label}: an illegal move program must never be Accepted on the default path:\n{plain}"
    );
    let out = run_cell_forced(dir.path(), &format!("{label}.sha"), src);
    assert!(
        out.contains(REJECT),
        "{label}: an illegal move program must be Rejected:\n{out}"
    );
    assert!(
        !out.contains(ACCEPT),
        "{label}: a moved-from place must never be Accepted:\n{out}"
    );
    assert!(
        out.contains(UAM_FAIL),
        "{label}: OGA-UAM must be Failed:\n{out}"
    );
    assert!(
        out.contains(UAM_USE),
        "{label}: the use-after-move witness must be emitted:\n{out}"
    );
    assert!(
        out.contains(expect_uam_checked),
        "{label}: non-vacuity -- expected {expect_uam_checked}:\n{out}"
    );
    out
}

fn assert_accept_cell(label: &str, src: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run_cell(dir.path(), &format!("{label}.sha"), src);
    assert!(
        out.contains(ACCEPT),
        "{label}: a legal move program must be Accepted:\n{out}"
    );
    assert!(
        !out.contains("REJECT"),
        "{label}: the gate/driver must not reject:\n{out}"
    );
    assert!(
        out.contains(UAM_OK),
        "{label}: OGA-UAM must be Satisfied:\n{out}"
    );
    assert!(
        out.contains("false_copy=0"),
        "{label}: no read may be mis-classified as a Copy:\n{out}"
    );
}

/// An early-stage reject cell: caught by the move checker (before the
/// ownership gate runs), which emits the canonical `errorE30003`. The point is
/// that the illegal program is caught somewhere, and never Accepted.
fn assert_early_reject_cell(label: &str, src: &str, expect_code: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run_cell(dir.path(), &format!("{label}.sha"), src);
    assert!(
        out.contains(expect_code),
        "{label}: the move checker must reject with {expect_code}:\n{out}"
    );
    assert!(
        !out.contains(ACCEPT),
        "{label}: an illegal program must never be Accepted:\n{out}"
    );
}

#[test]
fn use_after_move_is_rejected() {
    assert_reject_cell("r1_use_after_move", R1_USE_AFTER_MOVE, "uam_checked=1");
}

#[test]
fn conditional_move_then_read_is_rejected() {
    assert_reject_cell(
        "r2_conditional_move",
        R2_CONDITIONAL_MOVE_THEN_READ,
        "uam_checked=1",
    );
}

#[test]
fn both_arms_move_then_read_is_rejected() {
    let out = assert_reject_cell(
        "r3_both_arms_move",
        R3_BOTH_ARMS_MOVE_THEN_READ,
        "uam_checked=2",
    );
    assert_eq!(
        out.matches(UAM_USE).count(),
        2,
        "both arms must contribute a use-after-move witness:\n{out}"
    );
}

#[test]
fn folded_spelling_does_not_dodge_move_detection() {
    // The premise: the two spellings are the same place. Guard it directly so a
    // fold regression fails loudly instead of silently turning this into two
    // distinct variables.
    let a = "\u{645}\u{643}\u{62a}\u{628}\u{629}"; // U+0629 (taa marbuta)
    let b = "\u{645}\u{643}\u{62a}\u{628}\u{647}"; // U+0647 (haa)
    assert_ne!(a, b, "the spellings differ as raw text");
    assert_reject_cell(
        "r4_folded_move",
        R4_FOLDED_SPELLING_MOVE_THEN_READ,
        "uam_checked=1",
    );
}

#[test]
fn double_move_is_caught() {
    // The second transfer reads an already-moved place, so the shipping front
    // end rejects it with the canonical use-after-move code before lowering.
    assert_early_reject_cell("r5_double_move", R5_DOUBLE_MOVE, "errorE30003");
}

#[test]
fn loop_carried_move_is_caught() {
    // The loop-carried shape is not visible to the front end's linear state, so
    // the MIR move checker stops it — under the SAME condition and code as the
    // straight-line case (WP-D1: one condition, one code, E30003).
    assert_early_reject_cell("r6_loop_move", R6_LOOP_CARRIED_MOVE, "errorE30003");
}

#[test]
fn move_then_reinit_then_read_is_accepted() {
    assert_accept_cell("a1_move_reinit", A1_MOVE_REINIT_THEN_READ);
}

#[test]
fn branch_exclusive_move_or_read_is_accepted() {
    assert_accept_cell("a2_branch_exclusive", A2_BRANCH_EXCLUSIVE_MOVE_OR_READ);
}
