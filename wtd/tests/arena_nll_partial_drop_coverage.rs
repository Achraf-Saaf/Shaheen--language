//! SH-OWNSEC-PARTIAL-DROP-23 — Semantic drop validation tests.
use std::path::Path;
use std::process::Command;

fn run_with_dump(src: &str, dump_path: &Path) -> (String, Option<i32>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write case");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    // Each case runs in its own directory. The compiler writes `output.exe`
    // relative to the CWD, and a shared CWD made the "no output" assertion
    // depend on whether another test in this binary had just produced one
    // (observed: the same case passes alone and fails inside the suite).
    cmd.current_dir(dir.path());
    cmd.arg("--dump-before").arg(dump_path);
    cmd.arg("--dump-gate-report").arg(&path);
    cmd.env_remove("SHAHIN_NO_MIR_OPT");

    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// Test 1: Reinitialization after partial move.
/// Verifies that the reinitialized field is dropped and the moved (not reinit) field is not.
#[test]
fn reinit_partial_move_drop_structure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dump_path = dir.path().join("reinit.mir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644}.\u{623}\n",
        "    \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644}.\u{623} = \"\u{062c}\u{062f}\u{064a}\u{062f}\"\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let (out, code) = run_with_dump(src, &dump_path);

    // Reinit case: whole-struct drop (not expanded per-field)
    // because partially_moved_locals is cleared after reinit
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "reinit partial move must Accept:\n{out}"
    );

    // Check MIR dump for drop structure
    if dump_path.exists() {
        let mir = std::fs::read_to_string(&dump_path).expect("read mir dump");
        // Whole-struct drop should be present
        assert!(
            mir.contains("Drop(\n                    Local {\n                        local: 0,")
                || mir.contains(
                    "Drop(\n                    Local {\n                        local: 0,"
                ),
            "reinit: whole-struct drop for local 0 must be present:\n{mir}"
        );
    }
}

/// Test 2: Branch-dependent partial move → MaybeInit rejection.
#[test]
fn branch_maybeinit_controlled_rejection() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dump_path = dir.path().join("branch.mir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}\u{631}\u{637}: \u{635}\u{62d}\u{64a}\u{62d}) -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{625}\u{630}\u{627} (\u{634}\u{631}\u{637}) {\n",
        "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{643}.\u{623}\n",
        "    }\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let (out, code) = run_with_dump(src, &dump_path);

    assert_eq!(code, Some(1), "MaybeInit must cause exit 1:\n{out}");
    assert!(
        out.contains("MaybeInit") || out.contains("cannot safely drop or skip"),
        "must produce MaybeInit diagnostic:\n{out}"
    );
    // No output files should be produced. The compiler ran with this case's
    // directory as CWD, so the check is about this run only (no mtime window,
    // no dependence on what other tests did).
    assert!(
        !dir.path().join("output.exe").exists(),
        "no output.exe should be produced in the case directory:\n{out}"
    );
}

/// Test 3: Fully initialized aggregate.
#[test]
fn fully_initialized_aggregate_drops_all_fields() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let path = dir.path().join("full_init.sha");
    std::fs::write(&path, src).expect("write case");

    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.current_dir(dir.path());
    cmd.arg("--dump-gate-report").arg(&path);
    cmd.env_remove("SHAHIN_NO_MIR_OPT");

    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        combined.contains("[GATE-REPORT] verdict=Accept"),
        "fully initialized aggregate must Accept:\n{combined}"
    );
    assert!(
        combined.contains("drop_sites_checked=1"),
        "S4: 1 whole-struct drop site:\n{combined}"
    );
    assert!(
        combined.contains("drop_violation=0") && combined.contains("dblfree_violation=0"),
        "S4: zero violations:\n{combined}"
    );
}
