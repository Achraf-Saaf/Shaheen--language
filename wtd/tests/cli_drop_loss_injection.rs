//! AO-DROP-B1 — CLI-level **non-vacuity** injection tests (end-to-end).
//!
//! The unit batteries in `ownership_gate.rs` build a `MirFunction` by hand and
//! inject a loss directly. This file closes the gap named in the read-only
//! review (`AO-DROP-B1-GENERIC-GUARD-READONLY-REVIEW-01`): it compiles *real*
//! programs through the full pipeline (parse → AST → MIR → `S*` → passes), then
//! uses the test-only hook `inject_drop_loss_for_test` (env var
//! `SHAHIN_INJECT_DROP_LOSS`) to silently delete a destruction site while its
//! committed `MirDropRecord` stays:
//!   * `intra-block` — the block survives, only its `Drop` instruction goes;
//!   * `whole-block` — a non-entry `Drop`-bearing block is removed outright.
//!
//! Expected end-to-end behaviour, proving the drop-evidence check fires:
//!   * baseline (no injection): `verdict=Accept`, **no** `OGA-DROP-RECORD-GAP`;
//!   * injected loss: `verdict=Unavailable` + `OGA-DROP-RECORD-GAP`, exit 2.
//!
//! The hook is compiled in both debug and release profiles, so these tests run
//! and fail closed in both. It is inert unless `SHAHIN_INJECT_DROP_LOSS` is set.

use std::path::Path;
use std::process::Command;

/// Single basic block, exactly one emitted Drop (the `نص` local `س`).
const CASE_SINGLE_BLOCK: &str = "دالة main() -> عدد { متغير س = \"نص\"; ارجع 0 }";

/// Branchy program with a non-entry Drop-bearing block (`a2` witness).
const CASE_BRANCH: &str =
    "دالة main() -> عدد { إذا (1 == 1) { متغير س = \"نص\"; اطبع_عدد(1) } ارجع 0 }";

fn run_case(dir: &Path, file: &str, src: &str, inject: Option<&str>) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write case");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report").arg(&path);
    // Never inherit an injection mode from the ambient environment.
    cmd.env_remove("SHAHIN_INJECT_DROP_LOSS");
    if let Some(mode) = inject {
        cmd.env("SHAHIN_INJECT_DROP_LOSS", mode);
    }

    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// Assert the four end-to-end properties shared by both injection modes.
fn assert_pipeline_case(file: &str, src: &str, mode: &str) {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1) Baseline: the real pipeline keeps the Drop and its record aligned.
    let (base, _base_code) = run_case(dir.path(), file, src, None);
    assert!(
        base.contains("[GATE-REPORT] verdict=Accept"),
        "baseline must Accept (drop evidence aligned):\n{base}"
    );
    assert!(
        !base.contains("OGA-DROP-RECORD-GAP"),
        "baseline must not report a drop-record gap:\n{base}"
    );

    // 2) Inject a silent loss through the real CLI.
    let (inj, code) = run_case(dir.path(), file, src, Some(mode));
    assert!(
        inj.contains(&format!("[INJECT] SHAHIN_INJECT_DROP_LOSS={mode}")),
        "the injection hook must actually fire (target present):\n{inj}"
    );
    assert!(
        inj.contains("[GATE-REPORT] verdict=Unavailable"),
        "gate must fail closed on a lost Drop:\n{inj}"
    );
    assert!(
        inj.contains("OGA-DROP-RECORD-GAP"),
        "gate must name the drop-record gap:\n{inj}"
    );
    assert_eq!(
        code,
        Some(2),
        "`Unavailable` must exit 2 (evidence check non-vacuous end-to-end):\n{inj}"
    );
}

#[test]
fn cli_intra_block_drop_loss_is_unavailable_and_reported() {
    assert_pipeline_case("cli_intra.sha", CASE_SINGLE_BLOCK, "intra-block");
}

#[test]
fn cli_whole_block_drop_loss_is_unavailable_and_reported() {
    assert_pipeline_case("cli_whole.sha", CASE_BRANCH, "whole-block");
}
