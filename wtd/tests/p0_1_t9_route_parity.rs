// T9 follow-up: route parity evidence. The `--compare` mode runs the legacy
// and arena pipelines side by side and reports verdict-axis agreement.
// This test pins that on a shipping fixture the verdict axes agree, so a
// caller cannot pick the route that accepts.
#![allow(unused)]

use std::process::Command;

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