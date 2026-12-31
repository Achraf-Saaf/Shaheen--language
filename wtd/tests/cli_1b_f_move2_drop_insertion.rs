//! AO-F-MOVE2 - NLL drop-insertion coordinate fix (CLI, end-to-end).
//!
//! Pins the false Reject fixed by `AO-F-MOVE2-NLL-DROP-INSERTION-SCOPE-01.md`:
//! `nll::insert_automatic_drops` computed `last_use` once, on the pre-insert MIR, and
//! then inserted drops at those stale coordinates while mutating the same block. With
//! **two moves in one basic block** the earlier insertion shifted the block, so the
//! second drop landed on top of the move that consumes it; `drop_style_at` then saw the
//! local as still initialised, kept the drop, and the move was reported as a
//! use-after-drop (`E40001`) *before* the gate ran (no `[GATE-REPORT]` at all).
//!
//!   (A) `v_d` - two moves in one function - must Accept, both emitted moves must be
//!       graded (`uam_checked=2`), and no ownership error may be emitted.
//!   (B) the A/B lever `SHAHIN_NO_MIR_OPT` must not change `v_d`'s verdict.
//!   (C) `v_a` - the one-move control - must Accept with `uam_checked=1`.
//!
//! The sources are Arabic Script, embedded as `\u{...}` escapes so this file stays
//! ASCII-only. They are byte-identical to the probes used in the scope document.
//!
//! Non-vacuity (pre-fix evidence, this pass): the same `v_d` source printed
//! `[errorE40001] <use-after-drop: 'local_2' ... Location { block: 0, statement: 8 }>`
//! and produced no `[GATE-REPORT]`. The unit-level regression
//! `nll::tests::f_move2_drop_of_second_move_is_not_scheduled_before_it` fails on the
//! pre-fix tree with "Drop(local 2) at index 6 is scheduled BEFORE a later use".

use std::path::Path;
use std::process::Command;

/// `v_d` - two moves in one basic block (the false-Reject repro).
const V_D: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \"\u{628}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{642} = \u{639}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// `v_a` - the one-move control (accepted before and after the fix).
const V_A: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// Compile `src` through the real binary and return the combined stdout+stderr.
fn run(dir: &Path, file: &str, src: &str, no_mir_opt: bool) -> String {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write case");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report").arg(&path);
    // Never inherit the lever from the ambient environment.
    cmd.env_remove("SHAHIN_NO_MIR_OPT");
    if no_mir_opt {
        cmd.env("SHAHIN_NO_MIR_OPT", "1");
    }

    let out = cmd.output().expect("run shahin");
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The `[GATE-STATS]` line (its exact text is the whole intra-run signal).
fn stats_line(out: &str) -> String {
    out.lines()
        .find(|l| l.contains("[GATE-STATS]"))
        .unwrap_or("")
        .trim()
        .to_string()
}

/// (A) `v_d` must Accept, with both moves graded and no ownership error.
#[test]
fn f_move2_two_moves_in_one_block_accepts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "f_move2_v_d.sha", V_D, false);

    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "v_d: two moves in one block must Accept:\n{out}"
    );
    assert!(
        out.contains("false_move=0"),
        "v_d: no false-Move may remain:\n{out}"
    );
    assert!(
        out.contains("uam_checked=2"),
        "v_d: both emitted Move end-points must be cross-checked (non-vacuity):\n{out}"
    );
    assert!(
        !out.contains("[errorE40001]"),
        "v_d: the use-after-drop false positive must be gone:\n{out}"
    );
}

/// (B) The A/B lever must not change `v_d`'s verdict or gate statistics.
#[test]
fn f_move2_ab_lever_does_not_change_verdict() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on = run(dir.path(), "f_move2_v_d_opt.sha", V_D, false);
    let off = run(dir.path(), "f_move2_v_d_noopt.sha", V_D, true);

    assert!(
        on.contains("[GATE-REPORT] verdict=Accept"),
        "v_d (optimizer ON) must Accept:\n{on}"
    );
    assert!(
        off.contains("[GATE-REPORT] verdict=Accept"),
        "v_d (`SHAHIN_NO_MIR_OPT=1`) must Accept:\n{off}"
    );
    assert_eq!(
        stats_line(&on),
        stats_line(&off),
        "the A/B lever must not change v_d's gate statistics:\nON:\n{on}\nOFF:\n{off}"
    );
}

/// (C) The one-move control must still Accept, grading exactly one move.
#[test]
fn f_move2_one_move_control_accepts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "f_move2_v_a.sha", V_A, false);

    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "v_a: the one-move control must Accept:\n{out}"
    );
    assert!(
        out.contains("uam_checked=1"),
        "v_a: exactly one emitted Move end-point must be cross-checked:\n{out}"
    );
    assert!(
        !out.contains("[errorE40001]"),
        "v_a: no ownership error expected:\n{out}"
    );
}
