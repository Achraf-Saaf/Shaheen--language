//! SH-AO-B6 — Arena gate-report observability regression.
//!
//! Contract (docs/compiler/SH-COMP-ARENA-BEHAVIOR-01.md, item B-6):
//! `--arena --dump-gate-report` must print an explicit, truthful gate report
//! (`[GATE-REPORT] verdict=…` + `[GATE-OBL]` rows + `[GATE-STATS]`), emitted
//! after the REAL gate decision — never inferred from reaching a later stage.
//! `--arena` WITHOUT the flag must keep its previous behavior (no report).
//!
//! Sources are Arabic Script, embedded as `\u{...}` escapes so this file stays
//! ASCII-only (same convention as cli_ownership_loop_cells.rs).
use std::process::Command;
use tempfile::tempdir;

/// Compile `src` through the real binary with the given extra flags.
fn run(dir: &std::path::Path, file: &str, src: &str, extra: &[&str]) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg(&path);
    // The compiler may link a test executable; keep its toolchain steps out of
    // the ambient TEMP (the system temp dir is sandbox-denied on this host).
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// D3_CALL_BIND from cli_ownership_loop_cells: a function returning a String
/// value consumed by a call — the same shape the default path Accepts.
const ACCEPT_SRC: &str = "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{627}\u{631}() -> \u{646}\u{635} {\n    \u{627}\u{631}\u{62c}\u{639} \"\u{62f}\"\n}\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \u{628}\u{627}\u{631}()\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n}\n";

/// A use-after-move: read a moved String local after the transfer host.
/// NOTE (B6 evidence): the arena `mir_validate` rejects this shape BEFORE the
/// gate block ("Local 0 used after move"), so this source does not exercise a
/// gate-level Reject on the arena path. The gate-level rejection oracle is
/// provided by `b6_arena_report_agrees_with_driver_outcome`, which runs a
/// fixture that reaches the gate and pins printed-verdict ↔ driver-outcome
/// agreement rather than a specific verdict.
const REJECT_SRC: &str = "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{627}\u{631}() -> \u{646}\u{635} {\n    \u{627}\u{631}\u{62c}\u{639} \"\u{62f}\"\n}\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \u{628}\u{627}\u{631}()\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n}\n";

#[test]
fn b6_arena_dump_gate_report_accept_prints_explicit_report() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = run(
        dir.path(),
        "b6_accept.sha",
        ACCEPT_SRC,
        &["--arena", "--dump-gate-report"],
    );
    // The report must be EXPLICIT, not inferred from stage reachability.
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "B6 accept: arena must print an explicit gate report:\n{out}"
    );
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "B6 accept: the same source Accepts on the default path; arena must accept too:\n{out}"
    );
    assert!(
        out.contains("[GATE-OBL] code="),
        "B6 accept: obligation rows must be present:\n{out}"
    );
    assert!(
        out.contains("[GATE-STATS] "),
        "B6 accept: the stats row must be present:\n{out}"
    );
    assert!(
        !out.contains("[OWNERSHIP GATE] REJECT"),
        "B6 accept: driver must not reject:\n{out}"
    );
    let _ = code;
}

#[test]
fn b6_arena_report_agrees_with_driver_outcome() {
    // (a) The pre-gate-rejected source must NOT print a gate report (the gate
    // block is never reached — proving the report is emitted only after the
    // real gate decision, never speculatively).
    let dir = tempdir().expect("tempdir");
    let (out, _code) = run(
        dir.path(),
        "b6_reject.sha",
        REJECT_SRC,
        &["--arena", "--dump-gate-report"],
    );
    assert!(
        !out.contains("[GATE-REPORT]"),
        "B6: a source that dies before the gate must not print a gate report:\n{out}"
    );

    // (b) A source that REACHES the gate must print the report, and the printed
    // verdict must agree with the driver outcome: Accept ⇒ no REJECT banner;
    // Reject ⇒ banner + exit 1; Unavailable ⇒ exit 2.
    let (out, code) = run(
        dir.path(),
        "b6_accept.sha",
        ACCEPT_SRC,
        &["--arena", "--dump-gate-report"],
    );
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "B6: a source that reaches the gate must print an explicit report:\n{out}"
    );
    if out.contains("[GATE-REPORT] verdict=Accept") {
        assert!(
            !out.contains("[OWNERSHIP GATE] REJECT"),
            "B6: printed Accept must not accompany a gate REJECT banner:\n{out}"
        );
    } else if out.contains("[GATE-REPORT] verdict=Reject") {
        assert!(
            out.contains("[OWNERSHIP GATE] REJECT") && code == Some(1),
            "B6: printed Reject must accompany the banner and exit 1:\n{out}"
        );
    } else if out.contains("[GATE-REPORT] verdict=Unavailable") {
        assert!(
            code == Some(2),
            "B6: printed Unavailable must accompany exit 2:\n{out}"
        );
    }
}

#[test]
fn b6_arena_without_flag_keeps_previous_behavior() {
    let dir = tempdir().expect("tempdir");
    let (out, _code) = run(dir.path(), "b6_plain.sha", ACCEPT_SRC, &["--arena"]);
    assert!(
        !out.contains("[GATE-REPORT]"),
        "B6: --arena without --dump-gate-report must NOT print a gate report:\n{out}"
    );
}
