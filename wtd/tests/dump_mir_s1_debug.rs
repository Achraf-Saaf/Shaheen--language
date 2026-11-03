//! AO-DROP-PROJECTED-REEXPANSION-FIX-01 - projected-drop re-expansion (CLI).
//!
//! Pins the false Reject fixed by the audit
//! `AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md` (section 6) and the fix scope
//! `AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md`.
//!
//! Defect: `elaborate_drops` runs twice. Pass 1 expands the whole-local `Drop`
//! of a partially-moved struct into one `Drop` per residual (non-moved,
//! drop-owning) field. In pass 2 `drop_style_at` still returns `Open` for that
//! local (a projected `Drop` never marks the whole local `Uninit`, because
//! `transfer_instr` requires `place.is_simple()`), so the `Open` arm re-expanded
//! EACH residual field drop into the full residual set again => R*R drops of the
//! residual fields in a reachable block, reported as a double drop and Rejected.
//! That is a false Reject of a valid program (drop each residual field once).
//!
//! The fix: the `Open` arm of `elaborate_drops_in_mir` enters the per-field
//! expansion only when `place.projection().is_empty()`. An already-projected
//! drop (pass 1's residual destruction) is KEPT as-is - neither deleted (which
//! would leak) nor re-expanded (which would duplicate). `Dead` still prunes.
//!
//! R = number of residual drop-owning fields. The law was R*R before the fix and
//! R after it; R = 1 degenerates (1*1 = 1), which is why the original F-PMF3
//! remediation (`partial_then_scope_exit`, R = 1) could not see it.
//!
//!   (A) `S1` (R = 2) must Accept with exactly `drop_sites_checked=3` (= R + the
//!       moved-out temp).
//!   (B) `S3` (R = 3) must Accept with exactly `drop_sites_checked=4`.
//!   (C) `S2` (R = 1) control must still Accept with `drop_sites_checked=2`.
//!   (D) `S4` (no partial move) control must still Accept with
//!       `drop_sites_checked=1`.
//!   (E) the A/B lever `SHAHIN_NO_MIR_OPT` must not change S1's verdict/stats.
//!
//! Non-vacuity (pre-fix evidence, this pass): `S1` and `S3` printed
//! `[GATE-REPORT] verdict=Reject` with `OGA-DROP`/`OGA-DBLFREE` `status=Failed`
//! and `[OGA-DROP-DOUBLE-DROP] ... projection: [Field(1)] dropped again at
//! block 0 stmt 8`, byte-identical on the 2026-10-16 builds
//! (`p2_nolicm_target`, `shahin_pred2`). The unit-level regression
//! `drop_elaboration::tests::f_proj_reexpansion_elaborate_drops_is_idempotent_at_r2`
//! fails on the un-guarded tree with `left: 4, right: 2`.
//!
//! The sources are Arabic Script, embedded as `\u{...}` escapes so this file
//! stays ASCII-only. They are byte-identical to the probes in the audit
//! (`A:\opencode_tmp\mc\probe2\`).

use std::path::Path;
use std::process::Command;

/// `S1` - 3 drop-owning fields, field 0 moved out => R = 2.
const S1: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "    \u{62c}: \u{646}\u{635},\n",
    "}\n",
    "\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{643}.\u{623}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// `S2` - 2 drop-owning fields, field 0 moved out => R = 1 (control).
const S2: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{646}\u{627}\u{626}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "}\n",
    "\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{646}\u{627}\u{626}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\" }\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{643}.\u{623}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// `S3` - 4 drop-owning fields, field 0 moved out => R = 3.
const S3: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{631}\u{628}\u{627}\u{639}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "    \u{62c}: \u{646}\u{635},\n",
    "    \u{62f}: \u{646}\u{635},\n",
    "}\n",
    "\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{631}\u{628}\u{627}\u{639}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\", \u{62f}: \"\u{644}\" }\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{643}.\u{623}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// `S4` - 3 drop-owning fields, no field moved (whole-struct scope exit).
const S4: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "    \u{62c}: \u{646}\u{635},\n",
    "}\n",
    "\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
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

/// The whole `[GATE-STATS]` line (its `drop_sites_checked` is the signal).
fn stats_line(out: &str) -> String {
    out.lines()
        .find(|l| l.contains("[GATE-STATS]"))
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Assert the verdict is Accept and neither drop obligation failed.
fn assert_accept(label: &str, out: &str) {
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "{label}: must Accept after the fix:\n{out}"
    );
    assert!(
        !out.contains("status=Failed"),
        "{label}: no ownership obligation may fail:\n{out}"
    );
    assert!(
        !out.contains("DOUBLE-DROP") && !out.contains("MISSING-DROP"),
        "{label}: no double-drop / missing-drop may be reported:\n{out}"
    );
}

/// (A) `S1` (R = 2): the exact false Reject. Must Accept with 3 drop sites.
#[test]
fn d1_r2_partial_move_accepts_with_r_drop_sites() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "d1_s1.sha", S1, false);

    assert_accept("S1 (R = 2)", &out);
    assert!(
        out.contains("drop_sites_checked=3"),
        "S1 (R = 2): exactly R residual + 1 temp = 3 drop sites:\n{out}"
    );
    assert!(
        out.contains("drop_violation=0") && out.contains("dblfree_violation=0"),
        "S1 (R = 2): zero drop/dblfree violations:\n{out}"
    );
}

/// (B) `S3` (R = 3): must Accept with 4 drop sites (R*R = 9 before the fix).
#[test]
fn d1_r3_partial_move_accepts_with_r_drop_sites() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "d1_s3.sha", S3, false);

    assert_accept("S3 (R = 3)", &out);
    assert!(
        out.contains("drop_sites_checked=4"),
        "S3 (R = 3): exactly R residual + 1 temp = 4 drop sites:\n{out}"
    );
}

/// (C) `S2` (R = 1) control: must still Accept with 2 drop sites.
#[test]
fn d1_r1_control_still_accepts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "d1_s2.sha", S2, false);

    assert_accept("S2 (R = 1)", &out);
    assert!(
        out.contains("drop_sites_checked=2"),
        "S2 (R = 1): the R = 1 shape must be unchanged (R + 1 = 2):\n{out}"
    );
}

/// (D) `S4` (no partial move) control: must still Accept with 1 drop site.
#[test]
fn d1_whole_local_control_still_accepts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = run(dir.path(), "d1_s4.sha", S4, false);

    assert_accept("S4 (no move)", &out);
    assert!(
        out.contains("drop_sites_checked=1"),
        "S4 (no move): the whole-local drop must be unchanged (1 site):\n{out}"
    );
}

/// (E) The A/B lever must not change `S1`'s verdict or gate statistics.
#[test]
fn d1_ab_lever_does_not_change_verdict() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on = run(dir.path(), "d1_s1_opt.sha", S1, false);
    let off = run(dir.path(), "d1_s1_noopt.sha", S1, true);

    assert_accept("S1 (optimizer ON)", &on);
    assert_accept("S1 (`SHAHIN_NO_MIR_OPT=1`)", &off);
    assert_eq!(
        stats_line(&on),
        stats_line(&off),
        "the A/B lever must not change S1's gate statistics:\nON:\n{on}\nOFF:\n{off}"
    );
}
#[test]
fn dump_mir_for_s1_debug() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("d1_s1.sha");
    std::fs::write(&path, S1).expect("write case");

    let dump_path = dir.path().join("s1mir.txt");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-before").arg(&dump_path);
    cmd.arg("--dump-gate-report").arg(&path);
    cmd.env_remove("SHAHIN_NO_MIR_OPT");

    let out = cmd.output().expect("run shahin");
    println!("EXIT={}", out.status.code().unwrap_or(-1));
    let dump = std::fs::read_to_string(&dump_path).unwrap_or_default();
    println!("MIR DUMP LENGTH: {}", dump.len());
    // Print drop instructions
    for (i, line) in dump.lines().enumerate() {
        if line.contains("Drop(") {
            println!("DROP at line {}: {}", i + 1, line.trim());
        }
    }
    // Also print gate stats
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for line in combined.lines() {
        if line.contains("drop_sites_checked") {
            println!("GATE: {}", line.trim());
        }
    }
}
