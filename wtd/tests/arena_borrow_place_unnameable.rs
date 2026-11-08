// AO-ARENA-BORROW-SILENT-NULL-01 (#130) — an explicit `&place` the carrier cannot
// name must fail closed, not lower the integer 0.
//
// Measured 2026-11-06 (.temp/verify130/, `measure130.sh` — both binaries are kept
// and re-runnable):
//
// | fixture                      | pre-repair binary              | after repair                  |
// | ---------------------------- | ------------------------------ | ----------------------------- |
// | `خذ(&قيمة())` (call result)  | artifact PRESENT, walk accept, | `[AO-ARENA-BORROW-PLACE-      |
// |                              | Gate `verdict=Accept`,         | UNNAMEABLE-01]`, NO artifact, |
// |                              | `borrows_checked=0`, then the  | compile rc=1                  |
// |                              | program dies at 0xc0000005     |                               |
// | `خذ(&ج)` (a real place)      | exit 7, `borrows_checked=2`    | unchanged: exit 7, 2 borrows  |
//
// The defect was a *silence*, not a wrong verdict: `borrow_target_place` returns
// `None` for anything that is not an identifier or a projection chain, and the
// `ReferenceExpression` arm's `else` branch handed back
// `Operand::Constant(number_type(), Constant::Int(0))` with no diagnostic at all.
// So the MIR called `يأخذ(i64*)` with a null pointer, the borrow table stayed
// empty (which the Gate can only read as "nothing to check"), and the program
// compiled, ran, and crashed. That is the same shape as #123 and #104: a route
// that says nothing where another route says everything.
//
// What these cells pin: (1) an unnameable borrow target is a loud lowering error
// and produces NO executable; (2) a nameable one is unaffected — real borrow
// rows, real verdict, real return code; (3) the error is emitted on the shipping
// chain (`--arena --dump-gate-report`), not only under `--force`; (4) the corpus
// programs that spell `&` explicitly still pass, i.e. the gate does not fire on
// places the carrier can name.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A `&` whose target is a call result: no MIR place exists for it.
const BORROW_OF_CALL_RESULT: &str = r#"دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة قيمة() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    أرجع خذ(&قيمة())
}
"#;

/// The same callee with a place the carrier CAN name — the control that keeps
/// the fail-closed honest: it must not turn working borrows into errors.
const BORROW_OF_VARIABLE: &str = r#"دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    أرجع خذ(&ج)
}
"#;

/// A projection whose base is a call result — unnameable one level down, so the
/// recursion must still refuse rather than borrow a null base.
const BORROW_OF_PROJECTED_CALL_RESULT: &str = r#"هيكل سجل {
    قيمة: عدد
}
دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة اجلب() -> سجل {
    أرجع سجل { قيمة: 9 }
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    أرجع خذ(&اجلب().قيمة)
}
"#;

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// The shipping chain: `--arena --dump-gate-report`.
fn arena_report(exe: &str, source: &Path, dir: &Path) -> (String, PathBuf) {
    let out = Command::new(exe)
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (text, dir.join("output.exe"))
}

fn run(artifact: &Path, dir: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .ok()
        .and_then(|o| o.status.code())
}

const SYMBOL: &str = "AO-ARENA-BORROW-PLACE-UNNAMEABLE-01";

// ── (1) the silence is closed ────────────────────────────────────────────

#[test]
fn borrowing_a_call_result_is_a_loud_lowering_error_and_yields_no_executable() {
    let dir = tempfile::tempdir().expect("call-result workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "call_result.sha", BORROW_OF_CALL_RESULT);
    let (report, artifact) = arena_report(exe, &src, dir.path());

    assert!(
        report.contains(SYMBOL),
        "an explicit borrow of a value the carrier cannot name must name itself: {report}"
    );
    assert!(
        !artifact.exists(),
        "fail closed means NO executable — the pre-repair binary emitted one that \
         died at 0xc0000005 while the Gate printed Accept: {report}"
    );
}

#[test]
fn borrowing_a_projected_field_of_a_call_result_fails_closed_too() {
    let dir = tempfile::tempdir().expect("projection workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "projection.sha",
        BORROW_OF_PROJECTED_CALL_RESULT,
    );
    let (report, artifact) = arena_report(exe, &src, dir.path());

    assert!(
        report.contains(SYMBOL),
        "the refusal must reach through the projection, not stop at the field: {report}"
    );
    assert!(
        !artifact.exists(),
        "a null base is not a borrow: {report}"
    );
}

// ── (2) the gate does not fire where a place exists ──────────────────────

#[test]
fn an_explicit_borrow_of_a_variable_still_compiles_runs_and_is_counted() {
    let dir = tempfile::tempdir().expect("variable workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "variable.sha", BORROW_OF_VARIABLE);
    let (report, artifact) = arena_report(exe, &src, dir.path());

    assert!(
        !report.contains(SYMBOL),
        "a nameable place is not the defect: {report}"
    );
    assert!(
        report.contains("[GATE-REPORT] verdict=Accept"),
        "the control must still reach the Gate: {report}"
    );
    // Behaviour, not just the verdict: `خذ(&ج)` returns through the address.
    assert!(artifact.exists(), "the control must produce an artifact");
    assert_eq!(
        run(&artifact, dir.path()),
        Some(7),
        "the callee reads *س == 7 through the real borrow: {report}"
    );
    // And the borrow is in the execution table, so `borrows_checked` is not zero
    // (pre-repair the crash fixture reported zero — nothing existed to check).
    assert!(
        !report.contains("borrows_checked=0"),
        "a served borrow must be visible to the Gate's counter: {report}"
    );
}

// ── (3) the corpus is unaffected: `&` on real places keeps working ───────

#[test]
fn corpus_programs_with_explicit_borrows_do_not_hit_the_new_gate() {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let cases = [
        "compiler/lexer_state.sha",
        "compiler/token_array.sha",
        "src/stdlib/خيارات.sha",
    ];
    for case in cases {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(case);
        if !path.exists() {
            continue;
        }
        let dir = tempfile::tempdir().expect("corpus workspace");
        let staged = dir.path().join(path.file_name().unwrap());
        fs::copy(&path, &staged).expect("stage corpus program");
        let (report, _) = arena_report(exe, &staged, dir.path());
        assert!(
            !report.contains(SYMBOL),
            "{case} spells `&` only on places the carrier can name: {report}"
        );
    }
}
