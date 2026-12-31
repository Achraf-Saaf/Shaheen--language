// T1 follow-up: driver/gate override equivalence at the driver boundary.
// The gate-level `front_end_ownership_error` check is the single source of
// truth; the driver consumes `report.verdict` without re-deriving or
// overriding it. These subprocess tests pin the observed equivalence:
//   - a front-end ownership error (E30003) makes the gate Reject, and the
//     driver rejects with the same channel/exit; and
//   - a legal program makes the gate Accept, and the driver continues.
#![allow(unused)]

use std::process::Command;

fn run(src: &str, extra: &[&str]) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cell.sha");
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&path).arg("--stop-after").arg("mir").arg("--dump-gate-report");
    for a in extra {
        cmd.arg(a);
    }
    let out = cmd
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run shahin");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn t1_driver_rejects_exactly_when_gate_rejects() {
    // Front-end ownership error (use after move) reaches the gate under
    // --force and the gate records Reject.
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    اطبع(س)\n",
        "}\n",
    );
    let (code, stdout, stderr) = run(src, &["--force"]);
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Reject"),
        "gate must report Reject for a front-end ownership error:\n{stderr}"
    );
    assert!(
        stderr.contains("[OWNERSHIP GATE] REJECT"),
        "driver must reject when the gate rejects (no override to Accept):\n{stderr}"
    );
    assert_eq!(code, Some(1), "driver exit must match the gate Reject");
    assert!(
        !stderr.contains("[GATE-REPORT] verdict=Accept"),
        "driver must not report Accept for this program:\n{stderr}"
    );
    assert!(
        !stdout.contains("[STOP-AFTER mir]"),
        "a rejected program must halt at the gate:\n{stdout}"
    );
}

#[test]
fn t1_driver_accepts_exactly_when_gate_accepts() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    اطبع(ص)\n",
        "}\n",
    );
    let (code, stdout, stderr) = run(src, &[]);
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Accept"),
        "gate must Accept a legal move program:\n{stderr}"
    );
    assert!(
        !stderr.contains("[OWNERSHIP GATE] REJECT"),
        "driver must not reject when the gate Accepts:\n{stderr}"
    );
    assert_eq!(code, Some(0), "driver exit must match the gate Accept");
}
