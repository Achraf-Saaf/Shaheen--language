//! Symmetric fuzz coverage for borrow closures that escape through loops,
//! conditionals, and returns on the arena path. Each case must be rejected with
//! `AO-ARENA-CLOSURE-BORROW-ESCAPED` and must not emit an executable.
//! B25B remains tracked.

use std::fs;
use std::process::Command;

fn compile(source: &str, dir: &std::path::Path) -> (bool, String) {
    let source_path = dir.join("escape.sha");
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    (compile.status.success(), diag)
}

fn loop_escape() -> String {
    "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    متغير ع = 0\n    طالما (ع < 1) {\n        متغير س = نقطة { قيم: 10 }\n        ف = || { س.قيم }\n        ع = ع + 1\n    }\n    متغير ن = ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n".to_string()
}

fn conditional_escape() -> String {
    "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    اذا (صحيح) {\n        متغير س = نقطة { قيم: 10 }\n        ف = || { س.قيم }\n    }\n    متغير ن = ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n".to_string()
}

fn returned_escape() -> String {
    "هيكل نقطة { قيم: عدد }\n\nدالة صنع() -> auto {\n    متغير س = نقطة { قيم: 10 }\n    ارجع || { س.قيم }\n}\n\nدالة رئيسية() -> عدد {\n    متغير ف = صنع()\n    متغير ن = ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n".to_string()
}

#[test]
fn arena_closure_borrow_escape_fuzz_rejected() {
    let templates: [fn() -> String; 3] = [loop_escape, conditional_escape, returned_escape];

    let mut failures = Vec::new();
    for (i, tmpl) in templates.iter().enumerate() {
        let source = tmpl();
        let dir = tempfile::tempdir().expect("workspace");
        let (ok, diag) = compile(&source, dir.path());
        if ok || !diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED") || dir.path().join("output.exe").exists() {
            failures.push(format!("template {} expected rejection: {}", i, diag));
        }
    }

    assert!(
        failures.is_empty(),
        "borrow escape fuzz failures ({}):\n{}",
        failures.len(),
        failures.join("\n---\n")
    );
}