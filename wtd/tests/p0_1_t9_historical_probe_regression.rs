// Regression coverage for the two historical probe cases on every selectable
// route. Each route must report the same gate verdict and exit code, and no
// route may turn a rejected program into an Accept.
#![allow(unused)]

use std::process::Command;

fn manifest_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

#[test]
fn historical_probe_cases_accept_on_every_selectable_route() {
    for rel in ["tests/b23_probe_field_borrow.sha", "tests/b23_probe_move.sha"] {
        let path = manifest_dir().join(rel);
        for flag in [None, Some("--legacy"), Some("--arena")] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
            cmd.arg(&path)
                .arg("--stop-after")
                .arg("mir")
                .arg("--dump-gate-report");
            if let Some(f) = flag {
                cmd.arg(f);
            }
            let out = cmd.current_dir(manifest_dir()).output().expect("shahin must run");
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                gate_verdict(&text),
                Some("Accept"),
                "{rel} on {:?} must report Accept\n{text}",
                flag
            );
            assert_eq!(
                out.status.code(),
                Some(0),
                "{rel} on {:?} must exit 0\n{text}",
                flag
            );
        }
    }
}

#[test]
fn historical_probe_compare_reports_verdict_axis_agreement() {
    for rel in ["tests/b23_probe_field_borrow.sha", "tests/b23_probe_move.sha"] {
        let path = manifest_dir().join(rel);
        let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .arg(&path)
            .arg("--compare")
            .current_dir(manifest_dir())
            .output()
            .expect("shahin --compare must run");
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("VERDICT AXIS AGREES") && text.contains("same=true"),
            "{rel}: verdict axes must agree\n{text}"
        );
    }
}