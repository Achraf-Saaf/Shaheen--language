// T9 follow-up: route parity evidence. The `--compare` mode runs the legacy
// and arena pipelines side by side and reports verdict-axis agreement. In
// addition, both routes are exercised at the driver boundary on an accepting
// and a rejecting fixture; the gate verdict and exit code must agree across
// routes, so a caller cannot pick the route that accepts.
#![allow(unused)]

use std::process::Command;

fn run_route(fixture: &str, route: &str) -> (Option<i32>, String) {
    let bin = env!("CARGO_BIN_EXE_shahin");
    let path = format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), fixture);
    let mut cmd = Command::new(bin);
    cmd.arg(&path)
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report");
    if route == "arena" {
        cmd.arg("--arena");
    }
    let out = cmd
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("shahin driver must run");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code(), stderr)
}

#[test]
fn t9_compare_reports_verdict_axis_agreement() {
    let bin = env!("CARGO_BIN_EXE_shahin");
    let fixture = format!("{}/tests/simple_test.sha", env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(bin)
        .arg(&fixture)
        .arg("--compare")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("shahin --compare must run");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        combined.contains("VERDICT AXIS AGREES") || combined.contains("same=true"),
        "route parity: verdict axes must agree on simple_test.sha\n{combined}"
    );
}

#[test]
fn t9_gate_verdict_and_exit_agree_across_routes_accept_fixture() {
    let (legacy_code, legacy_err) = run_route("simple_test.sha", "legacy");
    let (arena_code, arena_err) = run_route("simple_test.sha", "arena");
    assert!(
        legacy_err.contains("[GATE-REPORT] verdict=Accept"),
        "legacy route must Accept simple_test.sha:\n{legacy_err}"
    );
    assert!(
        arena_err.contains("[GATE-REPORT] verdict=Accept"),
        "arena route must Accept simple_test.sha:\n{arena_err}"
    );
    assert_eq!(legacy_code, Some(0), "legacy Accept must exit 0");
    assert_eq!(arena_code, Some(0), "arena Accept must exit 0");
}

#[test]
fn t9_gate_verdict_and_exit_agree_across_routes_reject_fixture() {
    let (legacy_code, legacy_err) = run_route("gate_reject_double_release.sha", "legacy");
    let (arena_code, arena_err) = run_route("gate_reject_double_release.sha", "arena");
    assert!(
        legacy_err.contains("[GATE-REPORT] verdict=Reject"),
        "legacy route must Reject gate_reject_double_release.sha:\n{legacy_err}"
    );
    assert!(
        arena_err.contains("[GATE-REPORT] verdict=Reject"),
        "arena route must Reject gate_reject_double_release.sha:\n{arena_err}"
    );
    assert_eq!(legacy_code, Some(1), "legacy Reject must exit 1");
    assert_eq!(arena_code, Some(1), "arena Reject must exit 1");
}
