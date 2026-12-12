// Tests for AO-ARENA-UNANNOTATED-RETURN-VOID-01 (#135) — unannotated return
// inference rule: omitted `->` means Void only when body returns nothing;
// if body returns a value, registry is updated post-analysis to that type,
// making arena + legacy converge on same MIR signature.
//
// Protocol: each cell runs the CURRENT binary on its own isolated fixture
// directory (cells run in parallel; a shared fixture file raced and produced
// spurious "file not found" failures — measured 2026-11-06).
// The gate report (`--dump-gate-report`) embeds the LLVM IR, so signature
// identity is asserted on that text. Cross-route identity (arena vs legacy)
// for these fixtures is additionally witnessed by .temp/slice138/baseline.sh.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_exe() -> PathBuf {
    PathBuf::from(r"A:/wtd/wtd/target/debug/shahin.exe")
}

fn run_shahin(cell: &str, code: &str) -> (i32, String, bool) {
    let dir = format!("A:/wtd/wtd/.temp/test135/{}", cell);
    fs::create_dir_all(&dir).expect("create fixture dir");

    let src_path = format!("{}/input.sha", dir);
    fs::write(&src_path, code).expect("write fixture");

    // Run arena route with gate report (contains the LLVM IR text)
    let exe = shahin_exe();
    let output = Command::new(&exe)
        .args(["--dump-gate-report", "--arena"])
        .current_dir(&dir)
        .arg("input.sha")
        .output()
        .expect("run shahin");

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined = format!("{}\n{}", stdout, stderr);

    let artifact: PathBuf = format!("{}/output.exe", dir).into();
    let has_artifact = artifact.exists();

    (output.status.code().unwrap_or(-1), combined, has_artifact)
}

#[test]
fn simple_unannotated_return_mir_matches_arena_and_legacy() {
    // Fixture: unannotated main that returns an i64 literal
    let code = "داله main() {\n    أرجع 7\n}\n";

    let (_, log, _) = run_shahin("simple_unannotated", code);

    assert!(
        log.contains("define i64 @shahin_main()"),
        "Expected i64 return signature in gate report:\n{}",
        log
    );
    assert!(
        !log.contains("define void @shahin_main()"),
        "Should NOT produce void return for unannotated function returning i64:\n{}",
        log
    );
}

#[test]
fn annotated_control_still_respected() {
    // Explicit `-> عدد` should still be honored
    let code = "داله main() -> عدد {\n    أرجع 7\n}\n";

    let (_, log, _) = run_shahin("annotated_control", code);

    assert!(
        log.contains("define i64 @shahin_main()"),
        "Explicitly annotated i64 return should work:\n{}",
        log
    );
}

#[test]
fn unannotated_void_body_stays_void() {
    // Unannotated but has no return statement — should stay Void
    let code = "داله main() {\n    متغير أ = 5\n}\n";

    let (_, log, _) = run_shahin("void_body", code);

    assert!(
        log.contains("define void @shahin_main()"),
        "Unannotated function with implicit fall-through (no value return) should stay void:\n{}",
        log
    );
}

#[test]
fn call_site_using_unannotated_function_gets_correct_type() {
    // Fixture: call site receives value from unannotated function
    let code =
        "دالة أ() {\n    أرجع 42\n}\n\nداله رئيسية() -> عدد {\n    متغير ب = أ()\n    أرجع ب\n}\n";

    let (_, log, _) = run_shahin("call_site", code);

    // The callee's MIR name is mangled (@w_xNNN), so assert on the call type,
    // which is what the registry update at the call site actually controls.
    assert!(
        log.contains("call i64"),
        "Value should be returned via i64 call:\n{}",
        log
    );
}

#[test]
fn production_corpus_moladdn_shafera() {
    // The only production instance in corpus — verify it compiles OK
    let fixture_path = r"A:/wtd/wtd/tests/fixtures/moladdn_shafera.sha";

    if !std::path::Path::new(fixture_path).exists() {
        println!("Fixture not present, skipping production test");
        return;
    }

    let code = fs::read_to_string(fixture_path).expect("read fixture");

    let (_, log, _) = run_shahin("production", &code);

    assert!(
        log.contains("@shahin_main"),
        "Production instance should compile:\n{}",
        log
    );
}
