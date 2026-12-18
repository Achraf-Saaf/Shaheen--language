use std::{fs, process::Command};

fn compile_and_run_arena(source: &str) -> String {
    let dir = tempfile::tempdir().expect("create isolated Arena workspace");
    let source_path = dir.path().join("case.sha");
    fs::write(&source_path, source).expect("write Shahin source");

    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn Shahin compiler");

    assert!(
        compile.status.success(),
        "Arena compilation must pass the ownership gate and LLVM: stdout={} stderr={}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );

    let gate_output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        gate_output.contains("drop_violation=0"),
        "the body-scope drop obligation must be clean: {gate_output}"
    );
    assert!(
        gate_output.contains("dblfree_violation=0"),
        "the body-scope double-free obligation must be clean: {gate_output}"
    );

    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");

    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run compiled Shahin program");
    assert!(
        run.status.success(),
        "Arena output must run successfully: stdout={} stderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    String::from_utf8_lossy(&run.stdout)
        .replace("\r\n", "\n")
        .trim()
        .to_owned()
}

#[test]
fn while_body_owner_is_dropped_on_each_entered_iteration() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"owned\"\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\nowned\nowned");
}

#[test]
fn for_body_owner_is_dropped_on_each_entered_iteration() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    لكل i من 0 الى 2 {\n        متغير س = \"owned\"\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n    اطبع_عدد(ع)\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\nowned\nowned\n3");
}

#[test]
fn zero_iteration_loop_does_not_drop_an_uninitialized_body_local() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 0) {\n        متغير س = \"never initialized\"\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n    اطبع_عدد(ع)\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "0");
}

#[test]
fn break_edge_drops_body_owner_without_adding_a_drop_to_the_exit_predecessor() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"owned\"\n        اذا (ع == 1) { اكسر }\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n    اطبع_عدد(ع)\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\n1");
}

#[test]
fn continue_edge_drops_body_owner_before_the_back_edge() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"owned\"\n        ع = ع + 1\n        اذا (ع < 3) { أكمل }\n        اطبع_نص(س)\n    }\n    اطبع_عدد(ع)\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\n3");
}

#[test]
fn nested_block_owner_is_dropped_at_its_lexical_scope_exit() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 2) {\n        اذا (ع == 0) {\n            متغير س = \"owned\"\n            اطبع_نص(س)\n        }\n        ع = ع + 1\n    }\n    اطبع_عدد(ع)\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\n2");
}

#[test]
fn returned_body_owner_is_not_dropped_before_returning_from_loop() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ن = اصنع()\n    اطبع_نص(ن)\n    ارجع 0\n}\nدالة اصنع() -> نص {\n    متغير ج = 0\n    بينما ج < 1 {\n        متغير س = \"returned from loop\"\n        متغير ص = \"discarded owner\"\n        ارجع س\n    }\n    ارجع \"fallback\"\n}\n",
    );

    assert_eq!(output, "returned from loop");
}

#[test]
fn body_local_owner_moved_to_another_local_is_destroyed_exactly_once() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 2) {\n        متغير س = \"owned\"\n        متغير ص = س\n        اطبع_نص(ص)\n        ع = ع + 1\n    }\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "owned\nowned");
}

#[test]
fn returned_branch_owner_inside_loop_is_not_dropped_before_return() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ن = اصنع()\n    اطبع_نص(ن)\n    ارجع 0\n}\nدالة اصنع() -> نص {\n    متغير ج = 0\n    بينما ج < 1 {\n        اذا (ج == 0) {\n            متغير س = \"returned from nested branch\"\n            متغير ص = \"discarded branch owner\"\n            ارجع س\n        }\n        ج = ج + 1\n    }\n    ارجع \"fallback\"\n}\n",
    );

    assert_eq!(output, "returned from nested branch");
}

#[test]
fn body_local_use_after_move_remains_rejected() {
    let dir = tempfile::tempdir().expect("create isolated Arena workspace");
    let source_path = dir.path().join("use_after_move.sha");
    fs::write(
        &source_path,
        "دالة رئيسي() -> عدد {\n    متغير ج = 0\n    بينما ج < 1 {\n        متغير س = \"owned\"\n        متغير ص = س\n        اطبع_نص(س)\n        ج = ج + 1\n    }\n    ارجع 0\n}\n",
    )
    .expect("write use-after-move source");

    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn Shahin compiler");

    let diagnostics = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "Arena must reject a read after the body-local owner was moved: {diagnostics}"
    );
    assert!(
        diagnostics.contains("[E-USE-AFTER-MOVE]") && diagnostics.contains("بعد نقله"),
        "the rejection must be attributable to use-after-move through the shared \
         diagnostic model (stable code + user text, no engine Debug repr): {diagnostics}"
    );
    assert!(
        !diagnostics.contains("UseAfterMove {"),
        "the CLI must not print the ownership engine's Debug repr: {diagnostics}"
    );
}

#[test]
fn projected_owner_return_is_gate_clean() {
    let dir = tempfile::tempdir().expect("create isolated Arena workspace");
    let source_path = dir.path().join("projected_return.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { س: نص, ص: نص }\nدالة رئيسي() -> عدد {\n    متغير ن = اصنع()\n    متغير ج = 0\n    بينما ج < 4000 {\n        متغير ضائع = اصنع()\n        ج = ج + 1\n    }\n    اطبع_نص(ن)\n    ارجع 0\n}\nدالة اصنع() -> نص {\n    متغير ج = 0\n    بينما ج < 1 {\n        متغير ه = نقطة { س: \"escape\", ص: \"sibling\" }\n        ارجع ه.س\n    }\n    ارجع \"fallback\"\n}\n",
    )
    .expect("write projected-return source");

    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn Shahin compiler");

    let diagnostics = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        diagnostics.contains("[GATE-REPORT] verdict=Accept"),
        "projected field return must pass the Arena gate when its sibling is scheduled for drop: {diagnostics}"
    );
    assert!(
        diagnostics.contains("drop_violation=0") && diagnostics.contains("dblfree_violation=0"),
        "projected return must have no missing-drop or double-free violation: {diagnostics}"
    );
    let drop_sites = diagnostics
        .split("drop_sites_checked=")
        .nth(1)
        .and_then(|tail| tail.split_whitespace().next())
        .and_then(|value| value.parse::<usize>().ok())
        .expect("gate report must expose the checked drop-site count");
    // #29-A builds a struct literal directly in the binding's slot, so the
    // whole-struct temporary (and its redundant drop site) no longer exists;
    // the sibling field's own drop site is still scheduled — verified in the
    // dumped MIR as `Drop(local, projection=[Field(1)])`. Four sites is the
    // same ownership evidence with one fewer redundant temp.
    assert!(
        drop_sites >= 4,
        "the two-field escape case must retain the sibling field's drop site: {diagnostics}"
    );

    // When the external linker is available, exercise the escaped value after
    // 4,000 allocator-churn calls. Gate evidence remains mandatory in CI even
    // on hosts that cannot link target executables.
    if compile.status.success() {
        let executable = dir.path().join("output.exe");
        assert!(
            executable.exists(),
            "successful compile must produce output.exe"
        );
        let run = Command::new(&executable)
            .current_dir(dir.path())
            .output()
            .expect("run projected-return program");
        assert!(
            run.status.success(),
            "runtime failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "escape");
    }
}

#[test]
fn nested_projected_owner_return_remains_fail_closed_on_both_paths() {
    let root = tempfile::tempdir().expect("create isolated nested-projection workspace");
    let source = "هيكل فرعي { س: نص, ص: نص }\nهيكل حاوية { عنصر: فرعي, شقيق: نص }\nدالة رئيسي() -> عدد {\n    متغير ن = اصنع()\n    اطبع_نص(ن)\n    ارجع 0\n}\nدالة اصنع() -> نص {\n    متغير ج = 0\n    بينما ج < 1 {\n        متغير فرع = فرعي { س: \"escape\", ص: \"inner sibling\" }\n        متغير ه = حاوية { عنصر: فرع, شقيق: \"outer sibling\" }\n        ارجع ه.عنصر.س\n    }\n    ارجع \"fallback\"\n}\n";

    for (mode, use_arena) in [("legacy", false), ("arena", true)] {
        let dir = root.path().join(mode);
        fs::create_dir_all(&dir).expect("create isolated compiler workspace");
        let source_path = dir.join("nested_projected_return.sha");
        fs::write(&source_path, source).expect("write nested projected-return source");

        let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
        command.arg("--dump-gate-report");
        if use_arena {
            command.arg("--arena");
        }
        let compile = command
            .arg(&source_path)
            .current_dir(&dir)
            .env("TEMP", &dir)
            .env("TMP", &dir)
            .output()
            .expect("spawn Shahin compiler");

        let diagnostics = format!(
            "{}\n{}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr)
        );
        assert!(
            !compile.status.success(),
            "{mode} must reject the unsupported nested projected move: {diagnostics}"
        );
        assert!(
            !dir.join("output.exe").exists(),
            "{mode} must not emit an executable for the unsupported projection"
        );

        if use_arena {
            assert!(
                diagnostics.contains("نقل من حقل متداخل"),
                "Arena must explain that nested projected moves are unsupported: {diagnostics}"
            );
        } else {
            assert!(
                diagnostics.contains("[GATE-REPORT] verdict=Reject")
                    && diagnostics.contains("OGA-UAM-FALSE-COPY"),
                "Legacy must fail closed with its move-provenance witness: {diagnostics}"
            );
        }
    }
}

#[test]
fn match_arm_owner_is_dropped_at_its_arm_scope_exit() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 2) {\n        متغير خ = بعض(ع)\n        طابق خ {\n            بعض(ق) => {\n                متغير س = \"arm-owned\"\n                اطبع_نص(س)\n            },\n            لا_شيء => { }\n        }\n        ع = ع + 1\n    }\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "arm-owned\narm-owned");
}

#[test]
fn else_branch_owner_is_dropped_at_its_branch_scope_exit() {
    let output = compile_and_run_arena(
        "دالة رئيسي() -> عدد {\n    متغير ع = 0\n    طالما (ع < 2) {\n        اذا (ع == 0) {\n            ع = ع + 1\n        } والا {\n            متغير س = \"else-owned\"\n            اطبع_نص(س)\n            ع = ع + 1\n        }\n    }\n    ارجع 0\n}\n",
    );

    assert_eq!(output, "else-owned");
}
