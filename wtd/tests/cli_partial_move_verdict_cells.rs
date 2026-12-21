//! AO-OWNERSHIP-PROGRAM-01 - WP-D.2 verdict cells (default-path, end-to-end).
//!
//! WP-D.2 (`AO-OWNERSHIP-PROGRAM-01-WP-D-PARTIAL-MOVE-MATRIX-01.md` section 7)
//! mandates three verdict-level partial-move cells for a struct local `s`:
//!   (i)   move `s.a`, then read the WHOLE `s`           -> Reject (use-after-move);
//!   (ii)  move `s.a`, then read the UNMOVED `s.b`       -> Accept;
//!   (iii) move `s.a`, re-init `s.a`, then read the `s`  -> Accept.
//!
//! These cells cannot live in the `ownership_gate` unit suite: that suite drives
//! the ARENA path (`golden_drive` -> `ArenaToMir::generate_mir`), and
//! `src/arena_to_mir.rs:1080` deliberately rejects EVERY projected move
//! ("Option A", `AO-SH-OWNSEC-S6-PROJECTION-GUARD-01`). This file therefore
//! exercises the DEFAULT (production) path end-to-end through the real binary,
//! exactly like `tests/cli_drop_loss_injection.rs`.
//!
//! The source programs are Arabic Script and are embedded as `\u{...}` escapes
//! so this file stays ASCII-only (standing rule). The exact behaviour and the
//! per-path analysis are recorded in
//! `docs/compiler/AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`.
//!
//! Non-vacuity: on the pre-fix binaries (`baseline_target`, `p2_head_target`)
//! cells (ii)/(iii) are `[OWNERSHIP GATE] REJECT` and cell (i) emits no
//! `errorE40001`; therefore all three tests FAIL there and pass only after the
//! F-PMF3 field-read-as-move fix. This file pins that fix.
//!
//! WP-D1 update: cell (i) now reports the canonical ownership code
//! `[errorE30003]` (Arabic, named place) instead of the blanket MIR code
//! `E40001`; the rejection itself is unchanged.

use std::path::Path;
use std::process::Command;

/// Cell (i): two-field struct; move field a, then read the WHOLE struct.
/// Expected: Reject (a whole read after a field move is a use-after-move).
const CELL_I: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{645} { \u{62d}\u{642}\u{644}: \u{646}\u{635} \u{60c} \u{62d}\u{642}\u{644}2: \u{646}\u{635} }\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{645} { \u{62d}\u{642}\u{644}: \"\u{623}\" \u{60c} \u{62d}\u{642}\u{644}2: \"\u{628}\" };\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{632} = \u{646}.\u{62d}\u{642}\u{644};\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{648} = \u{646};\n",
    "}\n",
);

/// Cell (ii): two-field struct; move field a, then read the UNMOVED field b.
/// Expected: Accept (the remaining field is still valid).
const CELL_II: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{645} { \u{62d}\u{642}\u{644}: \u{646}\u{635} \u{60c} \u{62d}\u{642}\u{644}2: \u{646}\u{635} }\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{645} { \u{62d}\u{642}\u{644}: \"\u{623}\" \u{60c} \u{62d}\u{642}\u{644}2: \"\u{628}\" };\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{632} = \u{646}.\u{62d}\u{642}\u{644};\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{648} = \u{646}.\u{62d}\u{642}\u{644}2;\n",
    "}\n",
);

/// Cell (iii): one-field struct; move field a, re-init field a, then read struct.
/// Expected: Accept (the re-init restores the place).
const CELL_III: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{645} { \u{62d}\u{642}\u{644}: \u{646}\u{635} }\n",
    "\u{62f}\u{627}\u{644}\u{629} foo() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{645} { \u{62d}\u{642}\u{644}: \"\u{642}\" };\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{632} = \u{646}.\u{62d}\u{642}\u{644};\n",
    "    \u{646}.\u{62d}\u{642}\u{644} = \"\u{631}\";\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{648} = \u{646};\n",
    "}\n",
);

/// Compile `src` through the real binary and return (combined output, exit code).
fn run_cell(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write case");

    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(&path)
        .output()
        .expect("run shahin");

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// Cell (i): a whole read after a field move must be rejected, never Accepted.
#[test]
fn wpd2_move_field_then_read_whole_rejects() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, _code) = run_cell(dir.path(), "wpd2_cell_i.sha", CELL_I);

    assert!(
        out.contains("[errorE30001]"),
        "cell (i): a whole read after a field move must produce the canonical \
         use-after-move diagnostic:\n{out}"
    );
    assert!(
        !out.contains("[GATE-REPORT] verdict=Accept"),
        "cell (i): a use-after-move must never be Accepted:\n{out}"
    );
}

/// Shared assertions for the two legal (Accept) cells.
///
/// The two key properties are: (a) the gate Accepts; (b) the F-PMF3 false-Copy
/// defect is absent (`false_copy=0`, `OGA-UAM` Satisfied). `uam_checked=2`
/// is a non-vacuity guard: it proves the two field reads were really graded as
/// Moves (so a malformed/empty fixture cannot pass this test).
fn assert_accept_cell(label: &str, src: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, _code) = run_cell(dir.path(), &format!("wpd2_{label}.sha"), src);

    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "{label}: a legal partial move must be Accepted:\n{out}"
    );
    assert!(
        out.contains("[GATE-OBL] code=OGA-UAM name=use-after-move status=Satisfied"),
        "{label}: OGA-UAM must be Satisfied (no use-after-move):\n{out}"
    );
    assert!(
        out.contains("false_copy=0"),
        "{label}: a field read must not be a false-Copy (the F-PMF3 defect):\n{out}"
    );
    assert!(
        out.contains("uam_checked=2"),
        "{label}: exactly two move end-points must be cross-checked:\n{out}"
    );
}

/// Cell (ii): move one field, then read the other (unmoved) field.
#[test]
fn wpd2_move_field_then_read_other_field_accepts() {
    assert_accept_cell("cell_ii", CELL_II);
}

/// Cell (iii): move a field, re-init it, then read the whole struct.
#[test]
fn wpd2_move_field_reinit_then_read_whole_accepts() {
    assert_accept_cell("cell_iii", CELL_III);
}
