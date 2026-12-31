//! Fuzz coverage for direct struct/array field closure calls (`ح.ف()` / `م[0]()`),
//! both borrow and move capture, through the Arena MethodCall lowering path.
//! B25B remains tracked.

use std::fs;
use std::process::Command;

fn compile_and_run(source: &str, dir: &std::path::Path) -> (bool, String, String) {
    let source_path = dir.join("fuzz.sha");
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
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
    if !compile.status.success() {
        return (false, diag, String::new());
    }
    if !diag.contains("drop_violation=0") || !diag.contains("dblfree_violation=0") {
        return (false, diag, String::new());
    }
    let executable = dir.join("output.exe");
    if !executable.exists() {
        return (false, diag, String::new());
    }
    let run = Command::new(&executable).current_dir(dir).output().expect("run");
    let out = String::from_utf8_lossy(&run.stdout).trim().to_string();
    (run.status.success(), diag, out)
}

fn struct_case(move_kw: &str, value: &str) -> String {
    format!(
        "هيكل صندوق {{ قيم: نص }}\nهيكل حاوية {{ ف: auto }}\n\nدالة رئيسية() -> عدد {{\n    متغير س = صندوق {{ قيم: {} }}\n    متغير ح = حاوية {{ ف: {}|| {{ س.قيم }} }}\n    متغير ن = ح.ف()\n    اطبع_نص(ن)\n    ارجع 0\n}}\n",
        value, move_kw
    )
}

fn array_case(move_kw: &str, value: &str) -> String {
    format!(
        "هيكل صندوق {{ قيم: نص }}\n\nدالة رئيسية() -> عدد {{\n    متغير س = صندوق {{ قيم: {} }}\n    متغير م = [{}|| {{ س.قيم }}]\n    متغير ن = م[0]()\n    اطبع_نص(ن)\n    ارجع 0\n}}\n",
        value, move_kw
    )
}

#[test]
fn arena_closure_field_direct_fuzz_no_ice() {
    let cases: [(&str, &str, bool); 8] = [
        ("", "\"owned\"", true),
        ("نقل ", "\"owned\"", true),
        ("", "\"hello\"", false),
        ("نقل ", "\"hello\"", false),
        ("", "\"x\"", true),
        ("نقل ", "\"x\"", true),
        ("", "\"y\"", false),
        ("نقل ", "\"y\"", false),
    ];
    // (move_kw, value, is_struct)
    for (i, (mk, val, is_struct)) in cases.iter().enumerate() {
        let source = if *is_struct {
            struct_case(mk, val)
        } else {
            array_case(mk, val)
        };
        let dir = tempfile::tempdir().expect("workspace");
        let (ok, diag, out) = compile_and_run(&source, dir.path());
        let expected = val.trim_matches('"');
        assert!(
            ok && out == expected,
            "case {} failed: ok={} out={} expected={}\nsource:\n{}\ndiag:\n{}",
            i, ok, out, expected, source, diag
        );
    }
}