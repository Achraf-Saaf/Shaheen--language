//! AO-LEGACY-PROJ-SIBLING-LEAK-01 — release parity for a projected return.
//!
//! A function that returns one owned field of a two-owned-field aggregate
//! (`ارجع ه.أ`) transfers exactly that field to the caller. The *other* owned
//! field still belongs to the callee frame and must be destroyed there.
//!
//! Measured before the fix: the arena path emitted the sibling release (5
//! `shahin_free` sites on the whole program) while the legacy path emitted none
//! in the callee (1 site, the caller's release of the returned string) — a
//! silent destruction loss on every call, accepted by the gate because a leak is
//! not a double free.
//!
//! The assertion deliberately pins a mechanism, not a total: inside the function
//! that returns `i8*` (the callee), at least one `shahin_free` call must exist on
//! BOTH pipelines. Exact counts differ legitimately (the arena path also frees
//! its construction temporaries), so a total-count comparison would be brittle
//! in the other direction.

use std::fs;
use std::process::Command;

fn compile(source: &str, use_arena: bool) -> (String, std::path::PathBuf, Option<String>) {
    let dir = tempfile::tempdir().expect("create isolated projected-return workspace");
    let keep = dir.keep();
    let source_path = keep.join("projected_return.sha");
    fs::write(&source_path, source).expect("write projected-return source");

    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(&keep)
        .env("TEMP", &keep)
        .env("TMP", &keep);
    if use_arena {
        command.arg("--arena");
    }
    let compile = command.output().expect("spawn Shahin compiler");
    let diagnostics = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    let ir_path = keep.join("output.exe.ll");
    let ir = fs::read_to_string(&ir_path).ok();
    (diagnostics, keep, ir)
}

/// The body of every function whose LLVM signature returns `i8*`.
fn string_returning_functions(ir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in ir.lines() {
        if line.starts_with("define ") {
            let returns_str = line.starts_with("define i8* ");
            current = if returns_str {
                Some(String::new())
            } else {
                None
            };
            continue;
        }
        if line == "}" {
            if let Some(body) = current.take() {
                out.push(body);
            }
            continue;
        }
        if let Some(body) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

#[test]
fn projected_return_destroys_the_sibling_on_both_paths() {
    let source = "\
هيكل زوج { أ: نص, ب: نص }
دالة رئيسي() -> عدد {
    متغير ن = اصنع()
    اطبع_نص(ن)
    ارجع 0
}
دالة اصنع() -> نص {
    متغير ه = زوج { أ: \"هارب\", ب: \"شقيق\" }
    ارجع ه.أ
}
";

    for (mode, use_arena) in [("legacy", false), ("arena", true)] {
        let (diagnostics, dir, ir) = compile(source, use_arena);
        assert!(
            diagnostics.contains("[GATE-REPORT] verdict=Accept"),
            "{mode}: the projected return must stay gate-clean: {diagnostics}"
        );
        assert!(
            diagnostics.contains("drop_violation=0") && diagnostics.contains("dblfree_violation=0"),
            "{mode}: a sibling destruction must not introduce a missing-drop or double-free violation: {diagnostics}"
        );

        let executable = dir.join("output.exe");
        assert!(
            executable.exists(),
            "{mode}: successful compile must emit output.exe"
        );
        let run = Command::new(&executable)
            .current_dir(&dir)
            .output()
            .expect("run projected-return program");
        assert!(
            run.status.success(),
            "{mode}: runtime failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "هارب",
            "{mode}: the escaped field must survive the sibling's destruction"
        );

        let ir =
            ir.unwrap_or_else(|| panic!("{mode}: compiler must keep output.exe.ll for inspection"));
        let bodies = string_returning_functions(&ir);
        let callee = bodies
            .iter()
            .find(|body| body.contains("ret i8*"))
            .unwrap_or_else(|| panic!("{mode}: no i8*-returning callee in the IR"));
        assert!(
            callee.contains("call void @shahin_free"),
            "{mode}: the callee must destroy the non-escaping sibling owner; \
             a projected return that frees nothing in the callee is the destruction loss \
             this cell pins. IR body:\n{callee}"
        );
        assert!(
            callee.contains("fdrop_skip_"),
            "{mode}: the sibling destruction must be null-guarded so a field already \
             moved out is not released twice. IR body:\n{callee}"
        );
    }
}
