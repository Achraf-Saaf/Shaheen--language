use std::fs;
use std::process::Command;

#[test]
fn reference_field_access_preserves_semantic_pointee_type_on_both_paths() {
    for (mode, use_arena) in [("legacy", false), ("arena", true)] {
        let dir = tempfile::tempdir().expect("create isolated dereference workspace");
        let source_path = dir.path().join("deref_projected_return.sha");
        let source = r#"
هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ن = اصنع_ضمني()
    اطبع_نص(ن)
    متغير ص = اصنع_صريح()
    اطبع_نص(ص)
    ارجع 0
}
دالة اصنع_ضمني() -> نص {
    متغير ه = شخص { اسم: "escape", عمر: 1 }
    متغير م = &ه
    ارجع م.اسم
}
دالة اصنع_صريح() -> نص {
    متغير ه = شخص { اسم: "escape", عمر: 2 }
    متغير م = &ه
    ارجع (*م).اسم
}
"#;
        fs::write(&source_path, source).expect("write dereference source");

        let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
        command
            .arg("--dump-gate-report")
            .arg(&source_path)
            .current_dir(dir.path())
            .env("TEMP", dir.path())
            .env("TMP", dir.path());
        if use_arena {
            command.arg("--arena");
        }

        let compile = command.output().expect("spawn Shahin compiler");
        let diagnostics = format!(
            "{}\n{}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr)
        );
        assert!(
            diagnostics.contains("[GATE-REPORT] verdict=Accept"),
            "{mode}: shared-reference field reads must preserve valid borrow/drop evidence: {diagnostics}"
        );
        assert!(
            diagnostics.contains("drop_violation=0") && diagnostics.contains("dblfree_violation=0"),
            "{mode}: dereference path must remain clean at the ownership gate: {diagnostics}"
        );
        assert!(
            !diagnostics.contains("AO-ARENA-DEREF: cannot resolve semantic pointee type"),
            "{mode}: compiler must carry canonical Ref<T> local type into dereference codegen: {diagnostics}"
        );
        assert!(
            !diagnostics.contains("AO-ARENA-BORROW"),
            "{mode}: the borrow that seeds the dereference must resolve its canonical reference type: {diagnostics}"
        );

        // The gate contract is mandatory on every host. When the external linker
        // is available, execute the result and verify that the borrowed fields
        // became independent owned return values before their owners were dropped.
        if compile.status.success() {
            let executable = dir.path().join("output.exe");
            assert!(
                executable.exists(),
                "{mode}: successful compile must produce output.exe"
            );
            let run = Command::new(&executable)
                .current_dir(dir.path())
                .output()
                .expect("run dereference program");
            assert!(
                run.status.success(),
                "{mode}: runtime failed: {}",
                String::from_utf8_lossy(&run.stderr)
            );
            let stdout = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
            assert_eq!(stdout.trim(), "escape\nescape", "{mode}");
        }
    }
}
