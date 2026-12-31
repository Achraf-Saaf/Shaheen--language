// T9 follow-up: route parity evidence between the default (legacy) route and
// the arena production route. `--compare` runs the legacy and arena pipelines
// side by side and reports verdict-axis agreement. In addition, a corpus of
// Accept, Reject, and Unavailable fixtures is run at the driver boundary on the
// default route, explicit `--legacy`, and `--arena`: the gate verdict and exit
// code must agree, so a caller cannot pick a route that accepts a rejected
// program. `--stop-after mir` keeps Accept runs from reaching the backend.
#![allow(unused)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ACCEPT_FIXTURES: &[&str] = &[
    "tests/simple_test.sha",
    "tests/b23_probe_borrow.sha",
    "tests/b23_probe_field_borrow.sha",
    "tests/b23_probe_move.sha",
    "tests/b23_probe_ambig.sha",
    "tests/b23_probe_str.sha",
    "compiler/lexer_state.sha",
];

const REJECT_FIXTURES: &[&str] = &["tests/gate_reject_double_release.sha"];

/// Generic-only stdlib library: every function is generic and never lowered,
/// so both routes must report the honest evidence gap `Unavailable`.
const UNAVAILABLE_FIXTURE: &str =
    "src/stdlib/\u{645}\u{62c}\u{645}\u{648}\u{639}\u{627}\u{62a}.sha";

#[derive(Clone, Copy)]
enum Route {
    Default,
    Legacy,
    Arena,
}

impl Route {
    fn label(self) -> &'static str {
        match self {
            Route::Default => "default",
            Route::Legacy => "--legacy",
            Route::Arena => "--arena",
        }
    }

    fn flag(self) -> Option<&'static str> {
        match self {
            Route::Default => None,
            Route::Legacy => Some("--legacy"),
            Route::Arena => Some("--arena"),
        }
    }
}

struct RouteRun {
    code: Option<i32>,
    text: String,
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture_path(rel: &str) -> PathBuf {
    manifest_dir().join(rel)
}

fn gate_verdict(text: &str) -> Option<&str> {
    let marker = "[GATE-REPORT] verdict=";
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

fn run_route_path(path: &Path, route: Route, force: bool) -> RouteRun {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(path)
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report");
    if force {
        cmd.arg("--force");
    }
    if let Some(flag) = route.flag() {
        cmd.arg(flag);
    }
    let out = cmd
        .current_dir(manifest_dir())
        .output()
        .expect("shahin driver must run");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    RouteRun {
        code: out.status.code(),
        text,
    }
}

fn assert_route_parity(rel: &str, expected_verdict: &str, expected_code: i32, force: bool) {
    let path = fixture_path(rel);
    assert!(
        path.is_file(),
        "route-parity fixture is missing at {}",
        path.display()
    );
    let default = run_route_path(&path, Route::Default, force);
    let legacy = run_route_path(&path, Route::Legacy, force);
    let arena = run_route_path(&path, Route::Arena, force);

    for (route, run) in [
        (Route::Default, &default),
        (Route::Legacy, &legacy),
        (Route::Arena, &arena),
    ] {
        assert_eq!(
            gate_verdict(&run.text),
            Some(expected_verdict),
            "{rel} on {} must report verdict={expected_verdict}\n{}",
            route.label(),
            run.text
        );
        assert_eq!(
            run.code,
            Some(expected_code),
            "{rel} on {} must exit {expected_code}\n{}",
            route.label(),
            run.text
        );
    }

    // The default route is legacy until the controlled rollout flips it.
    assert_eq!(
        gate_verdict(&default.text),
        gate_verdict(&legacy.text),
        "{rel}: default route must match explicit --legacy\n{}",
        default.text
    );
    assert_eq!(
        default.code, legacy.code,
        "{rel}: default route exit code must match explicit --legacy"
    );

    // Cross-route parity: neither route may accept when the other rejects.
    assert_eq!(
        gate_verdict(&legacy.text),
        gate_verdict(&arena.text),
        "{rel}: legacy and arena routes must agree on the gate verdict\nlegacy:\n{}\narena:\n{}",
        legacy.text,
        arena.text
    );
    assert_eq!(
        legacy.code, arena.code,
        "{rel}: legacy and arena routes must agree on the exit code"
    );
}

#[test]
fn t9_accept_fixtures_agree_across_default_legacy_and_arena() {
    for rel in ACCEPT_FIXTURES {
        assert_route_parity(rel, "Accept", 0, false);
    }
}

#[test]
fn t9_reject_fixtures_agree_across_default_legacy_and_arena() {
    for rel in REJECT_FIXTURES {
        assert_route_parity(rel, "Reject", 1, false);
    }
}

#[test]
fn t9_unavailable_fixture_agrees_across_default_legacy_and_arena() {
    // `--force` is diagnostic-only here: Unavailable still exits 2 on both routes.
    assert_route_parity(UNAVAILABLE_FIXTURE, "Unavailable", 2, true);
}

#[test]
fn t9_compare_reports_verdict_axis_agreement() {
    let bin = env!("CARGO_BIN_EXE_shahin");
    for rel in [
        "tests/simple_test.sha",
        "tests/gate_reject_double_release.sha",
        "tests/b23_probe_move.sha",
        "compiler/lexer_state.sha",
    ] {
        let path = fixture_path(rel);
        let out = Command::new(bin)
            .arg(&path)
            .arg("--compare")
            .current_dir(manifest_dir())
            .output()
            .expect("shahin --compare must run");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let combined = format!("{stdout}\n{stderr}");
        assert!(
            combined.contains("VERDICT AXIS AGREES") && combined.contains("same=true"),
            "route parity: verdict axes must agree on {rel}\n{combined}"
        );
    }
}

#[test]
fn t9_compare_gate_verdicts_match_on_ownership_samples() {
    for (rel, expected_verdict, expected_code) in [
        ("tests/b23_probe_move.sha", "Accept", 0),
        ("tests/gate_reject_double_release.sha", "Reject", 1),
    ] {
        let path = fixture_path(rel);

        // `--compare` runs both pipelines in one process and reports the
        // ownership axis; it must agree on the verdict axis.
        let compare = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .arg(&path)
            .arg("--compare")
            .current_dir(manifest_dir())
            .output()
            .expect("shahin --compare must run");
        let compare_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&compare.stdout),
            String::from_utf8_lossy(&compare.stderr)
        );
        assert!(
            compare_text.contains("ownership: RUN"),
            "{rel}: --compare must report that the ownership axis ran\n{compare_text}"
        );
        assert!(
            compare_text.contains("same=true")
                && (compare_text.contains("VERDICT AXIS AGREES")
                    || compare_text.contains("VERDICT AND EVIDENCE AGREE")),
            "{rel}: --compare must agree on the ownership verdict axis\n{compare_text}"
        );

        // Run the same sample through the driver on both routes and check the
        // actual ownership-gate verdict and exit code match.
        let legacy = run_route_path(&path, Route::Default, false);
        let arena = run_route_path(&path, Route::Arena, false);
        let legacy_verdict = gate_verdict(&legacy.text)
            .unwrap_or_else(|| panic!("{rel}: legacy route printed no gate verdict\n{}", legacy.text));
        let arena_verdict = gate_verdict(&arena.text)
            .unwrap_or_else(|| panic!("{rel}: arena route printed no gate verdict\n{}", arena.text));
        assert_eq!(
            legacy_verdict, expected_verdict,
            "{rel}: legacy gate verdict must be {expected_verdict}\n{}",
            legacy.text
        );
        assert_eq!(
            arena_verdict, expected_verdict,
            "{rel}: arena gate verdict must be {expected_verdict}\n{}",
            arena.text
        );
        assert_eq!(
            legacy_verdict, arena_verdict,
            "{rel}: ownership-gate verdicts must match across routes"
        );
        assert_eq!(legacy.code, Some(expected_code), "{rel}: legacy exit code");
        assert_eq!(arena.code, Some(expected_code), "{rel}: arena exit code");
    }
}

#[test]
fn t9_use_after_move_is_rejected_on_both_routes() {
    // Front-end and gate reject this program on different routes, but no route
    // may turn the rejection into an Accept.
    let source = r#"دالة probe(ب: عدد) -> عدد {
    متغير اصل = "payload"
    اذا (ب > 0) {
        متغير منقول = اصل
        اطبع(منقول)
    }
    اطبع(اصل)
    أرجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    أرجع 0
}
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("t9_use_after_move.sha");
    fs::write(&path, source).expect("write use-after-move fixture");

    let default = run_route_path(&path, Route::Default, false);
    let arena = run_route_path(&path, Route::Arena, false);

    assert_eq!(default.code, Some(1), "legacy default must reject:\n{}", default.text);
    assert_eq!(arena.code, Some(1), "arena must reject:\n{}", arena.text);
    for (route, run) in [(Route::Default, &default), (Route::Arena, &arena)] {
        assert!(
            !run.text.contains("[GATE-REPORT] verdict=Accept"),
            "{} route must never Accept a use-after-move\n{}",
            route.label(),
            run.text
        );
        assert!(
            !run.text.contains("[STOP-AFTER mir]"),
            "{} route must halt before the backend\n{}",
            route.label(),
            run.text
        );
    }
    assert!(
        default.text.contains("[GATE-REPORT] verdict=Reject"),
        "legacy default rejects at the gate:\n{}",
        default.text
    );
    assert!(
        arena.text.contains("E30003"),
        "arena rejects the use-after-move at the front end:\n{}",
        arena.text
    );
}
