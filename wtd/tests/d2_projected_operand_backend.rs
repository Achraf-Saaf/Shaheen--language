//! SH-D2-IMPLEMENT-01 — projected operand backend regression.
use std::process::Command;
use tempfile::tempdir;

fn run(extra: &[&str]) -> (String, Option<i32>) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("pm.sha");
    std::fs::copy("tests/b23_probe_move.sha", &path).expect("copy fixture");
    // `dir` is moved into the command CWD below, so bind the path first and keep
    // the guard alive for the whole run.
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    // One directory per run: the compiler writes `output.exe`, `output.exe.ll` and
    // `output.exe_runtime.obj` into its CWD, and cargo runs the cells of this
    // target in parallel. Without this, two cells in this file — or a cell and a
    // manual probe — overwrite each other's executable and the failure surfaces as
    // a spurious compile error (the same isolation rule
    // `tests/e2e_execution_sweep.rs` records for the sweep).
    cmd.current_dir(&dir);
    for a in extra {
        cmd.arg(a);
    }
    let out = cmd
        .arg(&path)
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

#[test]
fn d2_projected_move_passes_llc_no_invalid_token() {
    let (out, code) = run(&[]);
    assert_eq!(
        code,
        Some(0),
        "projected move must compile through llc:\n{out}"
    );
    assert!(
        !out.contains(".[Field("),
        "must not emit invalid projected operand token:\n{out}"
    );
}

/// Superseded by AO-PROJECTION-MOVE-CARRIER-01.
///
/// The original cell asserted that the `--arena` path still REJECTED a
/// projected (partial field) move — projection-guard Option A. That guard no
/// longer governs the shape it named: the arena now materialises a depth-1
/// projected move as a real MIR move record, the ratified DBLFREE state table
/// rewrites the covering root destroy through drop elaboration, and the backend
/// nulls the moved place instead of double-freeing it. The guard still governs
/// the shapes the carrier refuses (depth > 1, element projections) and those
/// are pinned in `tests/arena_projection_move.rs`.
///
/// Measured on `tests/b23_probe_move.sha` (`.temp/probe63/b23_arena.out`,
/// 2026-11-03): exit code 0 — the program links AND runs — with no rejection
/// text on either stream and no invalid projected-operand token.
#[test]
fn d2_arena_accepts_projected_move_without_a_leaked_token() {
    let (out, code) = run(&["--arena"]);
    assert_eq!(
        code,
        Some(0),
        "arena must compile AND run a depth-1 projected move:\n{out}"
    );
    assert!(
        !out.contains("projection move") && !out.contains("مسقط"),
        "the projection guard must not fire on a supported depth-1 move:\n{out}"
    );
    assert!(
        !out.contains(".[Field("),
        "must not emit invalid projected operand token:\n{out}"
    );
}
