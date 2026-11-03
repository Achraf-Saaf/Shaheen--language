//! Arena NLL borrow-conflict regression (SH-OWNSEC-NLL-ARENA-06).
use std::process::Command;
use tempfile::tempdir;

fn run_src(src: &str, extra: &[&str]) -> (String, Option<i32>) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg("--arena");
    cmd.arg(&path);
    cmd.env("TEMP", "A:\\wtd\\test-tmp");
    cmd.env("TMP", "A:\\wtd\\test-tmp");
    let out = cmd.output().expect("run");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

#[test]
fn arena_double_mutable_borrow_fails_borrow_check() {
    let src = "دالة foo() {\n    متغير ن = 100\n    متغير ر1 = &mut ن\n    متغير ر2 = &mut ن\n}\n";
    let (out, code) = run_src(src, &[]);
    assert_ne!(code, Some(0), "double mutable borrow must fail:\n{out}");
    // AO-ARENA-OWNERSHIP-FAIL-CLOSED-01: the OwnershipPass is the borrow
    // checker and now stops compilation itself, so the earlier arena-NLL
    // sentence ("NLL validation failed") is no longer reached for this
    // program. The verdict contract is unchanged: a borrow-check rejection,
    // never a backend/gate misclassification.
    assert!(
        out.contains("لا يمكن الاستعارة المتغيرة") || out.contains("NLL validation failed"),
        "must be a borrow-check rejection, not gate/backend:\n{out}"
    );
    assert!(
        !out.contains("Backend error"),
        "must not reach the backend:\n{out}"
    );
}

#[test]
fn arena_single_mutable_borrow_passes_nll() {
    let src = "دالة foo() {\n    متغير ن = 100\n    متغير ر = &mut ن\n}\n";
    let (out, _code) = run_src(src, &[]);
    assert!(
        !out.contains("NLL validation failed"),
        "single borrow must not fail NLL:\n{out}"
    );
}

#[test]
fn arena_ownership_error_stops_before_the_backend() {
    // AO-ARENA-OWNERSHIP-FAIL-CLOSED-01. The canonical gate does not carry
    // every call-scoped borrow, so this `&متحرك` call against a live shared
    // borrow used to be printed as an ownership diagnostic and then compiled
    // and run (the test TEMP is writable, so the fail-open was observable as
    // exit 0). The ownership phase is the borrow checker; its rejection must
    // stop the pipeline exactly like the default path.
    let src = "دالة تعديل(س: &متحرك عدد) { اطبع_عدد(س); }\n\
               دالة رئيسية() {\n\
                   متغير أ = 1;\n\
                   متغير ر = &أ;\n\
                   تعديل(أ);\n\
                   اطبع_عدد(ر);\n\
               }\n";
    let (out, code) = run_src(src, &[]);
    assert_ne!(code, Some(0), "ownership rejection must stop compilation:\n{out}");
    assert!(
        out.contains("فشل تحليل الملكية (Arena)"),
        "must fail closed at the ownership phase:\n{out}"
    );
    assert!(
        out.contains("لا يمكن الاستعارة المتغيرة"),
        "the diagnostic itself must still be shown:\n{out}"
    );
    assert!(
        !out.contains("Backend error"),
        "must not reach the backend:\n{out}"
    );
}
