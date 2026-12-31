//! Fuzz coverage for move closures that escape through loops, conditionals, and
//! returns on the arena path. Each case must be rejected with
//! `AO-ARENA-CLOSURE-MOVE-ESCAPED` and must not emit an executable.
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
    "هيكل صندوق { قيم: نص }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    متغير ع = 0\n    طالما (ع < 1) {\n        متغير س = صندوق { قيم: \"owned\" }\n        ف = نقل || { س.قيم }\n        ع = ع + 1\n    }\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n".to_string()
}

fn conditional_escape() -> String {
    "هيكل صندوق { قيم: نص }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    اذا (صحيح) {\n        متغير س = صندوق { قيم: \"owned\" }\n        ف = نقل || { س.قيم }\n    }\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n".to_string()
}

fn returned_escape() -> String {
    "هيكل صندوق { قيم: نص }\n\nدالة صنع() -> auto {\n    متغير س = صندوق { قيم: \"owned\" }\n    ارجع نقل || { س.قيم }\n}\n\nدالة رئيسية() -> عدد {\n    متغير ف = صنع()\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n".to_string()
}

#[test]
fn arena_closure_move_escape_fuzz_rejected() {
    for (i, source) in [loop_escape(), conditional_escape(), returned_escape()]
        .iter()
        .enumerate()
    {
        let dir = tempfile::tempdir().expect("workspace");
        let (ok, diag) = compile(source, dir.path());
        assert!(
            !ok && diag.contains("AO-ARENA-CLOSURE-MOVE-ESCAPED") && !dir.path().join("output.exe").exists(),
            "case {} expected MOVE-ESCAPED rejection: {}",
            i, diag
        );
    }
}