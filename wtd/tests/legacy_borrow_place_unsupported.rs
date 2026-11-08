// AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01 (D-8) -- an explicit `&place` whose
// target the legacy MIR cannot name must fail closed.
//
// Measured 2026-11-08 (.temp/verify_d8/RESULTS_borrow.tsv), Windows default
// route, BEFORE the M2 element-place stage:
//
// | fixture                          | pre-repair                     | after the D-8 barrier                  |
// | -------------------------------- | ------------------------------ | ------------------------------------- |
// | `متغير س = &م[0]` (string)       | artifact PRESENT, rc 139       | `[AO-LEGACY-BORROW-PLACE-UNSUPPORTED- |
// |                                  | (0xc0000005 null dereference)  | 01]`, NO artifact, compile rc=1       |
// | `متغير ر = &أرقام[0]` (number)   | artifact PRESENT, rc 139       | same barrier, NO artifact             |
// | `&ج.عناصر[0]` (struct field)     | artifact PRESENT, rc 139       | same barrier, NO artifact             |
// | `&متحرك (م[0])` (mutable)        | artifact PRESENT, rc 139       | same barrier, NO artifact             |
// | `اقرأ(&أرقام[0])` (argument)     | artifact PRESENT, ran as null  | same barrier, NO artifact             |
// | `&ج` and `&ج.قيمة` (controls)    | exit 7 / 9, 2 borrows checked  | unchanged                             |
//
// Two separate silences produced this:
//
//   * `lower_variable` handled `&identifier` and `&obj.field` and then fell out
//     of the `ReferenceExpression` branch for every other target, leaving the
//     binding's slot uninitialised. MIR showed `StorageLive` with no `Assign`,
//     and codegen loaded through a null pointer.
//   * `lower_expression`'s `ReferenceExpression` arm ended with
//     `Operand::Constant(number_type(), Constant::Int(0))` -- an unnameable
//     borrow in argument position became a silent `0`.
//
// The barrier is `MIR_UNSUPPORTED_BORROW_PLACE` (E40009) and it is fatal, so
// `--force` cannot turn a missing place into an artifact either. This is a
// capability gap tagged for D-8, not an ownership verdict.
//
// M2 (2026-11-08) turned the INLINE element shapes (`[Index]`, `[Field, Index]`
// over string/number elements) into served places -- see
// tests/element_borrow_place.rs for their acceptance and run-time cells. The
// cases pinned HERE are the ones that are still unnameable in this carrier:
// a nested element (`[Index, Index]`), an element field (`[Index, Field]`),
// and a borrow through an explicit dereference.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SYMBOL: &str = "AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01";

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// Default (legacy) route with the gate report requested; `extra` adds flags
/// such as `--force`.
fn compile(exe: &str, source: &Path, dir: &Path, extra: &[&str]) -> (String, PathBuf) {
    let out = Command::new(exe)
        .args(extra)
        .arg("--dump-gate-report")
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

// ── (1) the two silences are closed ──────────────────────────────────────

/// A borrow through an explicit dereference: `&*مؤشر` names no projected
/// place in this carrier (the pointee has no local of its own).
const DEREF_BINDING: &str = r#"دالة رئيسية() -> عدد {
    متغير قيمة = 5
    متغير مؤشر = &قيمة
    متغير س = &*مؤشر
    أرجع 0
}
"#;

#[test]
fn binding_a_borrow_through_a_dereference_is_a_loud_error_and_yields_no_executable() {
    let dir = tempfile::tempdir().expect("binding workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "deref_binding.sha", DEREF_BINDING);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(SYMBOL),
        "a borrow target the carrier cannot name must name itself: {report}"
    );
    assert!(
        !artifact.exists(),
        "fail closed means NO executable -- the pre-repair binary emitted one \
         that dereferenced a null slot at run time: {report}"
    );
}

/// A nested element (`[Index, Index]`) has no slot address in M2: the slot of
/// `م[i]` holds a descriptor, not an inline value.
const NESTED_ELEMENT_ARGUMENT: &str = r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير م = [[1, 2], [3, 4]]
    أرجع اقرأ(&م[0][1])
}
"#;

#[test]
fn an_unnameable_borrow_in_argument_position_is_not_a_silent_zero() {
    let dir = tempfile::tempdir().expect("argument workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "nested_argument.sha",
        NESTED_ELEMENT_ARGUMENT,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(SYMBOL),
        "an unnameable borrow must never reach the backend as `0`: {report}"
    );
    assert!(
        !artifact.exists(),
        "no artifact may be produced for a borrow that was never made: {report}"
    );
}

// ── (2) the barrier survives --force ─────────────────────────────────────

#[test]
fn force_does_not_bypass_the_borrow_place_barrier() {
    let dir = tempfile::tempdir().expect("force workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "deref_force.sha", DEREF_BINDING);
    let (report, artifact) = compile(exe, &src, dir.path(), &["--force"]);

    assert!(
        report.contains(SYMBOL),
        "the barrier must still fire: {report}"
    );
    assert!(
        !artifact.exists(),
        "a compiler-invariant failure is fatal; --force must not emit a null-pointer program: {report}"
    );
}

// ── (3) nameable places are untouched ───────────────────────────────────

const VARIABLE_BORROW: &str = r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    أرجع اقرأ(&ج)
}
"#;

const FIELD_BORROW: &str = r#"هيكل سجل {
    قيمة: عدد
}
دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = سجل { قيمة: 9 }
    أرجع اقرأ(&ج.قيمة)
}
"#;

#[test]
fn borrows_of_variables_and_fields_still_compile_and_run() {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let cases = [("variable", VARIABLE_BORROW, 7), ("field", FIELD_BORROW, 9)];
    for (name, source, expected) in cases {
        let dir = tempfile::tempdir().expect("control workspace");
        let src = workspace(dir.path(), &format!("{name}.sha"), source);
        let (report, artifact) = compile(exe, &src, dir.path(), &[]);

        assert!(
            !report.contains(SYMBOL),
            "{name}: a nameable place is not the defect: {report}"
        );
        assert!(
            artifact.exists(),
            "{name}: the control must produce an artifact: {report}"
        );
        assert_eq!(
            run(&artifact, dir.path()),
            Some(expected),
            "{name}: the callee reads *س through the real borrow: {report}"
        );
    }
}
