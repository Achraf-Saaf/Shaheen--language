//! AO-MIR-RECORD-LOCATION-SYNC-1B - C2 closure: record <-> location sync (CLI, end-to-end).
//!
//! Pins the C2 record-maintenance closure conditions with end-to-end CLI tests:
//!
//!   (A) C1 - a regression test reproducing witness W1: a dead local removed by the
//!            lowering `optimize_mir` DCE, followed by a move, must Accept (the stale
//!            record that used to make it Reject is gone).
//!   (B) C2 - the A/B lever `SHAHIN_NO_MIR_OPT` must NOT change W1's verdict.
//!   (C)     the owner-ratified coupling witnesses (U2/C2/E1) must Reject via the
//!            genuine `OGA-UAM` obligation, never via a spurious `FALSE-MOVE`:
//!            `OGA-UAM=Failed`, `OGA-MOVE=Satisfied`, `false_move=0`.
//!   (D)     U3 is an ACCEPT witness, not a rejection witness: since the ratified
//!            parameter-borrow contract (ownership plan, continuation 20), a by-value
//!            parameter is caller memory, so binding it to a local is a borrow and a
//!            later read is legal. U3 must Accept with no `OGA-UAM-USE` and no
//!            `FALSE-MOVE`.
//!
//! The sources are Arabic Script, embedded as `\u{...}` escapes so this file stays
//! ASCII-only. Analysis and evidence:
//! `docs/compiler/AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-SCOPE-01.md`.
//!
//! Non-vacuity (documented pre-fix evidence, `C2-READONLY-REVIEW-01` section 6.1 and
//! `C2-E1-ADJUDICATION-01` section 5): on the pre-fix tree W1 was `Reject` (a stale
//! record at the wrong coordinate) and U3/U2/C2/E1 were rejected only by a spurious
//! `OGA-MOVE` FALSE-MOVE (`uam_checked=0`). Test (A) fails there, and test (C) fails its
//! `OGA-MOVE=Satisfied` / `false_move=0` / no-`FALSE-MOVE` assertions.

use std::path::Path;
use std::process::Command;

/// Witness W1 - a dead local removed by the lowering DCE, then a move (`W1` = `c2probe_c.sha`).
const W1: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{628}: \u{639}\u{62f}\u{62f}) -> \u{646}\u{635} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{628} + 1\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{633}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{62f} = \u{633}\n",
    "    \u{631}\u{62c}\u{639} \"\u{62a}\u{645}\"\n",
    "}\n",
);

/// Witness U3 - a parameter moved into a local, then read. Under the ratified
/// parameter-borrow contract this is legal: parameters are caller memory.
const U3: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{633}: \u{646}\u{635}) {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{627}\u{637}\u{628}\u{639}(\u{633})\n",
    "}\n",
);

/// Witness U2 - constant move then read, same block (no gap).
const U2: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{645}\u{631}\u{62d}\u{628}\u{627}\"\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "    \u{627}\u{637}\u{628}\u{639}(\u{633})\n",
    "}\n",
);

/// Witness C2 - `if`/`else` with a read-after-move in the taken branch.
const WITNESS_C2: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} foo(\u{628}: \u{639}\u{62f}\u{62f}) -> \u{646}\u{635} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{645}\u{631}\u{62d}\u{628}\u{627}\"\n",
    "    \u{625}\u{630}\u{627} (\u{628} > 0) {\n",
    "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "        \u{627}\u{637}\u{628}\u{639}(\u{633})\n",
    "        \u{631}\u{62c}\u{639} \u{635}\n",
    "    } \u{648}\u{625}\u{644}\u{627} {\n",
    "        \u{631}\u{62c}\u{639} \"\u{628}\"\n",
    "    }\n",
    "}\n",
);

/// Witness E1 - constant-initialised move, read after a folded branch (top level).
const E1: &str = concat!(
    "\u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{645}\u{631}\u{62d}\u{628}\u{627}\"\n",
    "\u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n",
    "\u{625}\u{630}\u{627} (1 > 0) { \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(1) } \u{648}\u{625}\u{644}\u{627} { \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(0) }\n",
    "\u{627}\u{637}\u{628}\u{639}(\u{633})\n",
);

/// Compile `src` through the real binary and return the combined stdout+stderr.
fn run(dir: &Path, file: &str, src: &str, no_mir_opt: bool) -> String {
    run_with(dir, file, src, no_mir_opt, false)
}

/// Same with `--force`: the shipping front end rejects a straight-line
/// use-after-move itself (`[errorE30003`) and stops the build before lowering,
/// so the gate — the instrument this file witnesses — never prints. `--force` is
/// the existing continue switch and does not change the non-zero exit code.
fn run_forced(dir: &Path, file: &str, src: &str) -> String {
    run_with(dir, file, src, false, true)
}

fn run_with(dir: &Path, file: &str, src: &str, no_mir_opt: bool, force: bool) -> String {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write case");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report");
    if force {
        cmd.arg("--force");
    }
    cmd.arg(&path);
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

/// (A / C1) W1 must Accept on the default path, and the move must really be graded
/// (a malformed or empty fixture cannot pass this test).
#[test]
fn c2_w1_dead_local_then_move_accepts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "c2_w1.sha", W1, false);

    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "W1: the stale record is gone, so the program must Accept:\n{out}"
    );
    assert!(
        out.contains("[GATE-OBL] code=OGA-MOVE name=move semantics status=Satisfied"),
        "W1: OGA-MOVE must be Satisfied (the move is served):\n{out}"
    );
    assert!(
        out.contains("false_move=0"),
        "W1: no false-Move may remain:\n{out}"
    );
    assert!(
        out.contains("uam_checked=1"),
        "W1: exactly one emitted Move end-point must be cross-checked (non-vacuity):\n{out}"
    );
}

/// (B / C2) The A/B lever `SHAHIN_NO_MIR_OPT` must not change W1's verdict or stats.
#[test]
fn c2_w1_ab_lever_does_not_change_verdict() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on = run(dir.path(), "c2_w1_opt.sha", W1, false);
    let off = run(dir.path(), "c2_w1_noopt.sha", W1, true);

    assert!(
        on.contains("[GATE-REPORT] verdict=Accept"),
        "W1 (optimizer ON) must Accept:\n{on}"
    );
    assert!(
        off.contains("[GATE-REPORT] verdict=Accept"),
        "W1 (`SHAHIN_NO_MIR_OPT=1`) must Accept:\n{off}"
    );
    assert_eq!(
        stats_line(&on),
        stats_line(&off),
        "the A/B lever must not change W1's gate statistics:\nON:\n{on}\nOFF:\n{off}"
    );
}

/// (C) The ratified coupling witnesses over owned locals must Reject via the
/// genuine `OGA-UAM` obligation, and never lean on a spurious `FALSE-MOVE`
/// (owner ruling C2-E1).
#[test]
fn c2_coupling_witnesses_reject_via_genuine_uam() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cases: [(&str, &str); 3] = [("U2", U2), ("C2", WITNESS_C2), ("E1", E1)];

    for (name, src) in cases {
        let plain = run(
            dir.path(),
            &format!("c2_witness_{name}_plain.sha"),
            src,
            false,
        );
        assert!(
            !plain.contains("[GATE-REPORT] verdict=Accept"),
            "{name}: the default path must never Accept a use-after-move:\n{plain}"
        );
        let out = run_forced(dir.path(), &format!("c2_witness_{name}.sha"), src);

        assert!(
            out.contains("[GATE-REPORT] verdict=Reject"),
            "{name}: a genuine use-after-move must Reject:\n{out}"
        );
        assert!(
            out.contains("[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed"),
            "{name}: the reject must be carried by the genuine OGA-UAM obligation:\n{out}"
        );
        assert!(
            out.contains("[GATE-OBL] code=OGA-MOVE name=move semantics status=Satisfied"),
            "{name}: OGA-MOVE must be Satisfied (no spurious FALSE-MOVE):\n{out}"
        );
        assert!(
            out.contains("false_move=0"),
            "{name}: false_move must be 0:\n{out}"
        );
        assert!(
            !out.contains("FALSE-MOVE"),
            "{name}: no spurious FALSE-MOVE diagnostic may be emitted:\n{out}"
        );
    }
}

/// (D) A by-value parameter is CALLER memory (continuation 20, 2026-11-01):
/// binding it to a local borrows it, so the later read is legal. U3 is the
/// counter-witness that pins the carve-out — it must not be reclassified as a
/// use-after-move by a later gate change.
#[test]
fn c2_byval_parameter_move_is_a_borrow() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "c2_witness_U3.sha", U3, false);

    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "U3: a by-value parameter binding is a borrow, so the program must Accept:\n{out}"
    );
    assert!(
        out.contains("[GATE-OBL] code=OGA-UAM name=use-after-move status=Satisfied"),
        "U3: OGA-UAM must be Satisfied — reading a borrowed parameter is not a use-after-move:\n{out}"
    );
    assert!(
        out.contains("[GATE-OBL] code=OGA-MOVE name=move semantics status=Satisfied"),
        "U3: OGA-MOVE must be Satisfied (no spurious FALSE-MOVE):\n{out}"
    );
    assert!(
        out.contains("false_move=0"),
        "U3: false_move must be 0:\n{out}"
    );
    assert!(
        !out.contains("OGA-UAM-USE") && !out.contains("FALSE-MOVE"),
        "U3: no use-after-move or FALSE-MOVE diagnostic may be emitted:\n{out}"
    );
}
