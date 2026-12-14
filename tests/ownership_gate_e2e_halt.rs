//! Ownership-Gate enforcement E2E — subprocess driver proof (BATCH-2/3
//! "Enforcement E2E Completion"), re-adjudicated against measured driver
//! behavior.
//!
//! Contract pinned here, at the driver boundary (`src/main.rs`):
//!   - ACCEPT      → `[GATE-REPORT] verdict=Accept` (stderr, under
//!                   `--dump-gate-report`) and the pipeline continues to
//!                   `[STOP-AFTER mir]` (stdout); exit 0.
//!   - REJECT      → `[GATE-REPORT] verdict=Reject` and `[OWNERSHIP GATE]
//!                   REJECT` (stderr); exit 1; the pipeline halts at the gate
//!                   (no `[STOP-AFTER mir]`).
//!   - UNAVAILABLE → exit 2 (`pipeline_decision`, src/ownership_gate.rs:1475,
//!                   unit-pinned at :7892). No shipping fixture reaches it, so
//!                   that leg is proven at the decision level and this file
//!                   asserts only the honest negative: no real fixture yields
//!                   the Unavailable verdict.
//!
//! Two stale assumptions of the previous revision are corrected, both measured:
//!   1. The phase-4 banner (`... MIR ... LLVM IR ...`) is printed at
//!      src/main.rs:1545, BEFORE the gate is evaluated at :1604. Its presence
//!      therefore says nothing about the verdict, and "a rejected program never
//!      reaches the marker" was structurally impossible
//!      (AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01 §D4). The banner's emoji
//!      itself is double-encoded mojibake in the driver source, so this test
//!      keys on the stable ASCII banner text, not on the emoji bytes.
//!   2. `tests/b23_probe_field_borrow.sha` is a legal projected borrow whose
//!      borrow record carries an anchored FactId: the gate reports
//!      `OGA-PROV Satisfied` with 0 OGA-07 violations and Accepts it
//!      (unit-pinned: `b23_oga07_projected_field_borrow_with_fact_is_accepted`,
//!      src/ownership_gate.rs:15581). It is an ACCEPT fixture here, not a
//!      Reject fixture; the Reject leg uses a real program whose front end
//!      accepts and whose gate evidence (OGA-DBLFREE) fails.
//!
//! The driver requires the project root as CWD (stdlib discovery falls back to
//! `src/stdlib`, `src/stdlib_loader.rs:63`) and writes a CWD-relative
//! `output.exe` (src/main.rs:1733 and :2363). The subprocesses in this binary
//! are therefore serialized with an in-process mutex so parallel tests cannot
//! clobber one another on that path.

use std::path::PathBuf;
use std::process::{Command, ExitStatus};
use std::sync::Mutex;

static DRIVER_LOCK: Mutex<()> = Mutex::new(());

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

/// Stable ASCII text of the phase-4 banner (src/main.rs:1545, pre-gate).
const PHASE_4_BANNER: &str = "LLVM IR";

fn run(fixture_name: &str) -> (ExitStatus, String, String) {
    let _guard = DRIVER_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let out = Command::new(bin())
        .arg(fixture(fixture_name))
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("shahin binary must run");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Same driver boundary as `run`, on the opt-in Arena route (`--arena`).
/// Serialized on the same lock: the driver writes a CWD-relative `output.exe`.
fn run_arena(fixture_name: &str) -> (ExitStatus, String, String) {
    let _guard = DRIVER_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let out = Command::new(bin())
        .arg(fixture(fixture_name))
        .arg("--arena")
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("shahin binary must run");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn assert_accept(fixture_name: &str) {
    let (status, stdout, stderr) = run(fixture_name);
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Accept"),
        "{fixture_name}: the gate must Accept\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("[OWNERSHIP GATE] REJECT"),
        "{fixture_name}: an accepted program must not print the reject channel\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("[STOP-AFTER mir]"),
        "{fixture_name}: an accepted program must continue past the gate\nstdout: {stdout}"
    );
    assert_eq!(
        status.code(),
        Some(0),
        "{fixture_name}: accepted + stopped after MIR must exit 0"
    );
}

#[test]
fn accept_whole_place_borrow_continues_past_gate() {
    assert_accept("b23_probe_borrow.sha");
}

#[test]
fn accept_projected_field_borrow_continues_past_gate() {
    // `&ن.حقل`: the borrow record carries an anchored FactId, so OGA-07 is
    // strict-Satisfied (2 end-points cross-checked, 0 violations). This is not
    // a Reject fixture; see the module comment and the unit pin at
    // src/ownership_gate.rs:15581.
    assert_accept("b23_probe_field_borrow.sha");
}

#[test]
fn accept_simple_program_continues_past_gate() {
    assert_accept("simple_test.sha");
}

#[test]
fn reject_double_release_halts_at_gate() {
    let (status, stdout, stderr) = run("gate_reject_double_release.sha");

    assert_eq!(
        status.code(),
        Some(1),
        "a gate rejection must exit 1\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Reject"),
        "the driver must report the Reject verdict\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("[OWNERSHIP GATE] REJECT"),
        "the driver's reject channel must fire\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("code=OGA-DBLFREE") && stderr.contains("status=Failed"),
        "the concrete counter-evidence must be the Failed DBLFREE obligation\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("NO VERDICT"),
        "an evidence-backed rejection is Reject, never Unavailable\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains("[STOP-AFTER mir]"),
        "a rejected program must halt at the gate\nstdout: {stdout}"
    );
    // The phase banner precedes the gate (src/main.rs:1545 vs :1604): assert
    // it is PRESENT so nobody re-introduces the structurally impossible
    // "marker absent ⇒ rejected" rule.
    assert!(
        stdout.contains(PHASE_4_BANNER),
        "the phase banner is printed before the gate; it must not be treated as a verdict signal\nstdout: {stdout}"
    );
}

#[test]
fn reject_double_release_halts_at_gate_arena() {
    // AO-ARENA-FN-NAME-UNSANITIZED-01 (W2): the Arena route must reach the SAME
    // sound Reject as legacy on this genuinely unsafe program. Before the fix
    // the Arena callee was keyed by its raw Arabic name ("ك") while the call
    // site used the sanitized symbol ("w_x643"), so the gate's interprocedural
    // release summary never matched and the callee's `shahin_free` was dropped
    // as `unknown-callee` — an unsound Accept (3 sites, 1 unjudged). The producer
    // now sanitizes the definition name (arena_to_mir.rs lower_function), so the
    // callee's release propagates: 4 sites checked, 0 evidence gaps, U1 + R1.
    let (status, stdout, stderr) = run_arena("gate_reject_double_release.sha");

    assert_eq!(
        status.code(),
        Some(1),
        "the Arena route must reject this double-release (exit 1)\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Reject"),
        "Arena must report the Reject verdict\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("[OWNERSHIP GATE] REJECT"),
        "Arena's reject channel must fire\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("code=OGA-DBLFREE") && stderr.contains("status=Failed"),
        "the concrete counter-evidence must be the Failed DBLFREE obligation\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("DBLFREE-RELEASE-U1") && stderr.contains("DBLFREE-RELEASE-R1"),
        "Arena must surface the same use-after-release + double-release evidence as legacy\nstderr: {stderr}"
    );
    // The unsound-Accept signature must be gone: no unjudged unknown-callee site,
    // and the anchored evidence scope must cover all 4 sites with 0 gaps.
    assert!(
        !stderr.contains("unknown-callee") && !stderr.contains("reported, not judged"),
        "the callee release must be judged, not dropped as unknown-callee\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("4 destruction/release/access/escape site(s) checked, 0 evidence gap(s)"),
        "Arena evidence must match legacy: 4 sites checked, 0 gaps\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains("[STOP-AFTER mir]"),
        "a rejected program must halt at the gate on the Arena route too\nstdout: {stdout}"
    );
}

#[test]
fn unavailable_is_unit_pinned_and_unheld_by_real_fixtures() {
    // Exit 2 for Unavailable is pinned by `pipeline_decision`
    // (src/ownership_gate.rs:1475) and its unit tests (:7892). No shipping
    // fixture presents that verdict to the driver — this test keeps the
    // absence honest instead of fabricating a synthetic gate verdict.
    for (name, expected_exit) in [
        ("b23_probe_field_borrow.sha", 0),
        ("b23_probe_borrow.sha", 0),
        ("simple_test.sha", 0),
        ("gate_reject_double_release.sha", 1),
    ] {
        let (status, stdout, stderr) = run(name);
        assert!(
            !stderr.contains("verdict=Unavailable")
                && !stderr.contains("[OWNERSHIP GATE] UNAVAILABLE"),
            "{name}: real fixtures never reach Unavailable\nstderr: {stderr}"
        );
        assert!(
            !stderr.contains("NO VERDICT"),
            "{name}: the gate always decides on these real fixtures\nstderr: {stderr}"
        );
        assert_eq!(
            status.code(),
            Some(expected_exit),
            "{name}: exit code must match the measured verdict\nstdout: {stdout}\nstderr: {stderr}"
        );
    }
}
