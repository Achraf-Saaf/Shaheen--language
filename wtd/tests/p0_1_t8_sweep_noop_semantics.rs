// T8 follow-up: whole-local sweep no-op semantic justification.
// A whole-local move vacates the entire storage, so the compiler's scheduled
// scope-exit sweep drop is a legal no-op. A projection move leaves the root
// owning the remaining fields, so a covering root drop is R2 (no exemption).
// The exemption is whole-local ONLY. These tests pin the positive semantic
// case at the driver boundary; the negative control is the gate unit test
// `wpc_c6b_projection_move_followed_by_covering_drop_is_rejected`
// (src/ownership_gate.rs) and `dblfree_projection_move_then_root_drop_is_r2_no_exemption`.
#![allow(unused)]

use std::process::Command;

#[test]
fn t8_whole_local_sweep_noop_is_legal_noop_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    اطبع(ص)\n",
        "}\n",
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cell.sha");
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&path)
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run shahin");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Accept"),
        "whole-local sweep no-op must be Accepted:\n{stderr}"
    );
    assert!(
        stderr.contains("code=OGA-DBLFREE") && stderr.contains("status=Satisfied"),
        "OGA-DBLFREE must be Satisfied for the sweep no-op:\n{stderr}"
    );
    assert!(
        stderr.contains("whole-local sweep no-op honored"),
        "the gate must record the whole-local sweep no-op exemption:\n{stderr}"
    );
    assert!(
        stderr.contains("dblfree_violation=0"),
        "the sweep no-op must produce zero dblfree violations:\n{stderr}"
    );
    assert_eq!(out.status.code(), Some(0));
}
