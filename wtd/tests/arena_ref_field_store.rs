use std::fs;
use std::process::Command;

#[test]
fn arena_mutable_reference_field_store_updates_the_original_owner() {
    let dir = tempfile::tempdir().expect("create isolated mutable-reference workspace");
    let source_path = dir.path().join("ref_field_store.sha");
    let source = r#"
هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    م.عمر = 41;
    (*م).عمر = 42;
    ارجع ه.عمر;
}
"#;
    fs::write(&source_path, source).expect("write mutable-reference source");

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
        "a unique mutable reference must authorize its projected field writes: {diagnostics}"
    );
    assert!(
        diagnostics.contains("drop_violation=0") && diagnostics.contains("dblfree_violation=0"),
        "reference field writes must preserve drop and double-free evidence: {diagnostics}"
    );
    assert!(
        !diagnostics.contains("AO-ARENA-REF-FIELD-STORE"),
        "supported direct and explicit dereference field writes must not hit the old refusal"
    );

    if compile.status.success() {
        let executable = dir.path().join("output.exe");
        assert!(
            executable.exists(),
            "successful compile must produce output.exe"
        );
        let run = Command::new(&executable)
            .current_dir(dir.path())
            .output()
            .expect("run mutable-reference field-store program");
        assert!(
            run.status.success(),
            "runtime failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(run.status.code(), Some(42));
    }
}

#[test]
fn arena_shared_reference_field_store_is_rejected() {
    let dir = tempfile::tempdir().expect("create isolated shared-reference workspace");
    let source_path = dir.path().join("shared_ref_field_store.sha");
    let source = r#"
هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 }
    متغير م = &ه
    م.عمر = 42
    ارجع ه.عمر
}
"#;
    fs::write(&source_path, source).expect("write shared-reference source");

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
        !diagnostics.contains("[GATE-REPORT] verdict=Accept"),
        "a shared reference must never authorize a field write: {diagnostics}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "shared-reference field write must not produce an executable"
    );
}

#[test]
fn arena_overlapping_mutable_reference_field_stores_are_rejected() {
    let dir = tempfile::tempdir().expect("create isolated aliasing workspace");
    let source_path = dir.path().join("overlapping_mut_refs.sha");
    let source = r#"
هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    متغير ن = &mut ه;
    م.عمر = 41;
    ن.عمر = 42;
    ارجع ه.عمر;
}
"#;
    fs::write(&source_path, source).expect("write overlapping mutable-reference source");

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
        !diagnostics.contains("[GATE-REPORT] verdict=Accept"),
        "two live mutable references to the same owner must not be accepted: {diagnostics}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "overlapping mutable references must not produce an executable"
    );
}

#[test]
fn arena_mutable_reference_string_field_store_transfers_ownership() {
    let dir = tempfile::tempdir().expect("create isolated string-field workspace");
    let source_path = dir.path().join("ref_string_field_store.sha");
    let source = r#"
هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    متغير جديد = "after";
    م.اسم = جديد;
    اطبع_نص(ه.اسم);
    ارجع 0;
}
"#;
    fs::write(&source_path, source).expect("write string field-store source");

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
        "mutable reference must transfer the owned string into the original field: {diagnostics}"
    );
    assert!(
        diagnostics.contains("drop_violation=0") && diagnostics.contains("dblfree_violation=0"),
        "string field replacement must preserve drop and double-free evidence: {diagnostics}"
    );

    if compile.status.success() {
        let executable = dir.path().join("output.exe");
        assert!(
            executable.exists(),
            "successful compile must produce output.exe"
        );
        let run = Command::new(&executable)
            .current_dir(dir.path())
            .output()
            .expect("run string field-store program");
        assert!(
            run.status.success(),
            "runtime failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
        assert_eq!(stdout.trim(), "after");
    }
}

#[test]
fn arena_nested_field_store_through_reference_is_rejected_on_both_syntax_forms() {
    for assignment in ["م.بيانات.قيمة = 42;", "(*م).بيانات.قيمة = 42;"] {
        let dir = tempfile::tempdir().expect("create isolated nested-reference workspace");
        let source_path = dir.path().join("nested_ref_field_store.sha");
        let source = r#"
هيكل بيانات { قيمة: عدد }
هيكل صندوق { بيانات: بيانات }
دالة رئيسي() -> عدد {
    متغير ه = صندوق { بيانات: بيانات { قيمة: 1 } };
    متغير م = &mut ه;
    __ASSIGNMENT__
    ارجع ه.بيانات.قيمة;
}
"#
        .replace("__ASSIGNMENT__", assignment);
        fs::write(&source_path, source).expect("write nested field-store source");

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
            diagnostics.contains("AO-ARENA-REF-FIELD-STORE"),
            "nested reference-rooted field store must fail closed for {assignment}: {diagnostics}"
        );
        assert!(
            !diagnostics.contains("[GATE-REPORT] verdict=Accept"),
            "nested field assignment must not pass the ownership gate: {diagnostics}"
        );
        assert!(
            !dir.path().join("output.exe").exists(),
            "nested reference field write must not produce an executable"
        );
    }
}
