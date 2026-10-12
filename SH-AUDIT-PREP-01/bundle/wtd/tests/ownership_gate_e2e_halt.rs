//! Ownership-Gate enforcement E2E — subprocess driver proof (BATCH-2/3
//! "Enforcement E2E Completion").
//!
//! Proves REAL driver enforcement over REAL shipping fixtures, per Lead
//! decision #4: only natural enforcement is ever demonstrated — `--force` is
//! never used, and nothing here synthesizes a verdict the gate did not reach.
//!
//! The three-way verdict contract (pinned at the driver boundary):
//!   - ACCEPT   → the pipeline CONTINUES past the gate into the backend marker
//!                `4c️⃣` (main.rs:1035). No exit-code assertion: the LLVM
//!                backend tools are absent in this environment, so a later
//!                phase exits non-zero — the gate's continuation is what this
//!                test proves.
//!   - REJECT   → `pipeline_decision(Reject, false)==Halt{exit_code:1}`; the
//!                process exits 1 BEFORE the backend marker.
//!   - UNAVAILABLE → `pipeline_decision(Unavailable, false)==Halt{exit_code:2}`
//!                (unit-pinned in `src/ownership_gate.rs` — see
//!                `pipeline_decision_force_preserves_original_verdict` and the
//!                STOP-list battery at :5098). Empirically NO real fixture
//!                reaches an Unavailable gate verdict: every gate-reaching
//!                program Accepts or Rejects (OGA-07 strictness catches the
//!                whole-place-borrow Unavailable door as a Failed obligation,
//!                and missing-drop / double-free structure Rejects). Exit 2 is
//!                therefore proven at the decision level only — honestly
//!                documented, never fabricated from a synthetic fixture.

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

fn run(fixture_name: &str) -> (std::process::ExitStatus, String, String) {
    let out = Command::new(bin())
        .arg(fixture(fixture_name))
        .output()
        .expect("shahin binary must run");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn reject_field_borrow_halts_1_before_backend() {
    let (status, stdout, stderr) = run("b23_probe_field_borrow.sha");

    assert_eq!(status.code(), Some(1), "OGA-07 strict rejection must exit 1\nstdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("HARD REJECT"), "must print the HARD REJECT verdict\nstdout: {stdout}");
    assert!(
        !stdout.contains("4c️"),
        "a rejected program must NEVER reach the backend marker\nstdout: {stdout}"
    );
    assert!(
        !stdout.contains("NO VERDICT"),
        "an OGA-07-strict rejection is REJECT, never Unavailable\nstdout: {stdout}"
    );
}

#[test]
fn accept_borrow_continues_into_backend() {
    let (status, stdout, stderr) = run("b23_probe_borrow.sha");

    assert!(stdout.contains("ACCEPT"), "clean borrow must ACCEPT\nstdout: {stdout}\nstderr: {stderr}");
    assert!(
        stdout.contains("4c️"),
        "an ACCEPTED program must continue into the backend marker\nstdout: {stdout}"
    );
    assert!(!stdout.contains("HARD REJECT"), "clean borrow must not reject\nstdout: {stdout}");
    // No exit-code assertion: the compiler's backend tools are absent here, so a
    // later phase legitimately fails. Only the gate's continuation is under test.
    assert!(status.code().is_some(), "driver must exit deterministically");
}

#[test]
fn accept_simple_program_continues_into_backend() {
    let (status, stdout, stderr) = run("simple_test.sha");

    assert!(stdout.contains("ACCEPT"), "simple_test.sha must ACCEPT\nstdout: {stdout}\nstderr: {stderr}");
    assert!(
        stdout.contains("4c️"),
        "an ACCEPTED program must continue into the backend marker\nstdout: {stdout}"
    );
    assert!(status.code().is_some(), "driver must exit deterministically");
}

#[test]
fn unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures() {
    // The exit-2 Unavailable verdict is not reachable from any real source
    // (documented above). The honest proof of the "unavailable never yields
    // ACCEPT / success" contract (AC-3) is the driver decision mapping, which
    // lives at the unit level and is pinned there. This subprocess test keeps
    // the invariant honest by asserting that neither gate-reaching fixture
    // family ever presents the Unavailable verdict to the driver:
    for (name, expecting_reject) in [
        ("b23_probe_field_borrow.sha", true),
        ("b23_probe_borrow.sha", false),
        ("simple_test.sha", false),
    ] {
        let (status, stdout, _) = run(name);
        let saw_no_verdict = stdout.contains("NO VERDICT");
        assert!(
            !saw_no_verdict,
            "{name}: real probes never reach Unavailable — verdict must be Accept or Reject\nstdout: {stdout}"
        );
        if expecting_reject {
            assert_eq!(status.code(), Some(1), "{name} must exit 1");
        }
    }
}