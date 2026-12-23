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
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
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
    // checker and stops compilation itself.
    //
    // Restated to the canonical diagnostic model (#90 / #116), measured
    // 2026-11-05: the walk prints `[E-BORROW-CONFLICT]` with an Arabic position
    // and `verdict=reject`, so the old sentence ("لا يمكن الاستعارة المتغيرة") and
    // the older arena-NLL line are both absence-pins on tokens the CLI no longer
    // emits. The verdict contract is unchanged: a borrow-check rejection, never a
    // backend/gate misclassification.
    assert!(
        out.contains("[E-BORROW-CONFLICT]"),
        "must be a borrow-check rejection, not gate/backend:\n{out}"
    );
    assert!(
        out.contains("[SH-UNI-WALK] verdict=reject"),
        "the walk must record the rejection it is the authority for:\n{out}"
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
    //
    // AO-ARENA-REF-ANNOT-01 restated this witness, it did not weaken it. The
    // original source passed the place bare -- `تعديل(أ)` -- which was only ever
    // accepted because the arena resolved a `&متحرك عدد` annotation to `Unknown`
    // and therefore had no parameter type to check against. With the annotation
    // resolving to a real reference type (the behaviour the legacy route and the
    // corpus both have -- see `tests/golden/llvm/mut_ref_param/source.sha`, which
    // calls `foo(&متحرك ن)`), a bare place is a type error and the program stops
    // at the semantic stage before the walk. That refusal is correct, but it pins
    // nothing about fail-closed behaviour, so the witness now uses the call form
    // the language actually has. Both routes still refuse it: the arena walk with
    // `MutBorrowWhileSharedBorrow` at real positions, legacy with `E30002` at
    // `2:1` dummies (measured 2026-11-05; the position gap is AO-GATE-NO-POSITIONS-01).
    let src = "دالة تعديل(س: &متحرك عدد) { اطبع_عدد(س); }\n\
               دالة رئيسية() {\n\
                   متغير أ = 1;\n\
                   متغير ر = &أ;\n\
                   تعديل(&متحرك أ);\n\
                   اطبع_عدد(ر);\n\
               }\n";
    let (out, code) = run_src(src, &[]);
    assert_ne!(
        code,
        Some(0),
        "ownership rejection must stop compilation:\n{out}"
    );
    assert!(
        out.contains("فشل تحليل الملكية (Arena)"),
        "must fail closed at the ownership phase:\n{out}"
    );
    // Restated to the canonical diagnostic model (#90 / #116), measured
    // 2026-11-05: the walk's own line is now
    // `[E-BORROW-CONFLICT] تعارض في الاقتراض على المتغير «أ»: … (السطر 5، العمود 28)`.
    // The old sentence ("لا يمكن الاستعارة المتغيرة") is a token the CLI stopped
    // emitting; requiring it pinned nothing about fail-closed behaviour. The
    // position is asserted too, because a borrow refusal without one is
    // AO-GATE-NO-POSITIONS-01 again.
    assert!(
        out.contains("[E-BORROW-CONFLICT]"),
        "the diagnostic itself must still be shown, under the model's tag:\n{out}"
    );
    assert!(
        out.contains("السطر") && out.contains("العمود"),
        "the ownership refusal must carry a real position:\n{out}"
    );
    assert!(
        out.contains("[SH-UNI-WALK] verdict=reject"),
        "the walk must record the rejection:\n{out}"
    );
    assert!(
        !out.contains("Backend error"),
        "must not reach the backend:\n{out}"
    );
}
