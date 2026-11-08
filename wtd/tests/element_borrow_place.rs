// D-8 M2 — an element borrow is a real place (`Place[Index]`) that runs.
//
// Before M2 the legacy carrier refused every `&م[i]` with
// `AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01` (E40009): the shape was safe (no
// artifact) but the language could not express a reference to an element.
// M2 lowers the borrow to `Place { local: <array>, projection: [Field*, Index(index_local)] }`
// and the backend addresses the slot with `shahin_array_element_ref`, which
// fails closed at run time instead of handing out a null referent.
//
// The contract for the shape and the per-layer requirements is
// docs/compiler/SH-UNIFICATION-01-CONTRACT-D8-ELEMENT-PLACE.md.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SYMBOL: &str = "AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01";

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// Default (legacy) route with the gate report requested; `extra` adds flags
/// such as `--force` or `--stop-after mir`.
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

fn run(artifact: &Path, dir: &Path) -> Output {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .expect("run artifact")
}

fn run_code(artifact: &Path, dir: &Path) -> Option<i32> {
    run(artifact, dir).status.code()
}

// ── (1) the element is a place that carries a read ───────────────────────

const ELEMENT_BINDING_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    متغير س = &أرقام[0]
    أرجع *س
}
"#;

#[test]
fn an_element_borrow_reads_the_slot_it_names() {
    let dir = tempfile::tempdir().expect("binding workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_read.sha", ELEMENT_BINDING_READ);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        !report.contains(SYMBOL),
        "a supported element borrow is not the D-8 barrier any more: {report}"
    );
    assert!(
        artifact.exists(),
        "an element borrow must produce an artifact: {report}"
    );
    assert_eq!(
        run_code(&artifact, dir.path()),
        Some(10),
        "`*س` must read the element `س` borrows: {report}"
    );
}

// ── (2) argument position is the same place ─────────────────────────────

const ELEMENT_ARGUMENT: &str = r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرجع اقرأ(&أرقام[1])
}
"#;

#[test]
fn an_element_borrow_in_argument_position_passes_the_slot() {
    let dir = tempfile::tempdir().expect("argument workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_argument.sha", ELEMENT_ARGUMENT);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        !report.contains(SYMBOL),
        "argument position used to become a silent `0`; it is now the same place: {report}"
    );
    assert!(
        artifact.exists(),
        "the argument cell must produce an artifact: {report}"
    );
    assert_eq!(
        run_code(&artifact, dir.path()),
        Some(20),
        "the callee must read the second element through the borrow: {report}"
    );
}

// ── (3) a mutable element borrow writes where it points ─────────────────

const ELEMENT_MUTABLE_WRITE: &str = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    متغير س = &متحرك (أرقام[1])
    *س = 7
    أرجع أرقام[1]
}
"#;

#[test]
fn a_mutable_element_borrow_writes_the_slot() {
    let dir = tempfile::tempdir().expect("mutable workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_write.sha", ELEMENT_MUTABLE_WRITE);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        !report.contains(SYMBOL),
        "`&متحرك (م[1])` names a mutable element place: {report}"
    );
    assert!(
        artifact.exists(),
        "the mutable cell must produce an artifact: {report}"
    );
    assert_eq!(
        run_code(&artifact, dir.path()),
        Some(7),
        "the write must land in the slot the borrow names: {report}"
    );
}

// ── (3b) a string written through the borrow is owned by the slot ────────

const ELEMENT_STRING_WRITE: &str = r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    *س = "ت"
    اطبع(كلمات[0])
    أرجع 0
}
"#;

#[test]
fn a_string_written_through_an_element_borrow_is_owned_by_the_slot() {
    let dir = tempfile::tempdir().expect("string element workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_string_write.sha", ELEMENT_STRING_WRITE);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "the shape is served; the string value is the object under test: {report}"
    );
    // The element slot owns its string. Storing the literal's static pointer
    // there made the array's element drop free() a program image address, and
    // the process died at teardown with STATUS_HEAP_CORRUPTION (0xc0000374).
    // A zero exit is therefore part of the assertion, not just the text.
    let out = run(&artifact, dir.path());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the slot must own the replacement and release it exactly once: {stdout} {stderr}"
    );
    assert!(
        stdout.contains('ت'),
        "the write must replace the element's value: {stdout}"
    );
}

// ── (4) an array held by a struct field is a place too ──────────────────

const STRUCT_FIELD_ELEMENT: &str = r#"هيكل حاوية {
    عناصر: مصفوفة<عدد>
}
دالة اقرأ(ح: &حاوية) -> عدد {
    متغير س = &ح.عناصر[1]
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير عناصر = [10, 20]
    متغير ح = حاوية { عناصر: عناصر }
    أرجع اقرأ(&ح)
}
"#;

#[test]
fn a_struct_array_field_element_borrow_is_a_place() {
    let dir = tempfile::tempdir().expect("field workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "field_element.sha", STRUCT_FIELD_ELEMENT);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        !report.contains(SYMBOL),
        "`&ح.عناصر[i]` is `[Field, Index]`, a served shape: {report}"
    );
    assert!(
        artifact.exists(),
        "the field element cell must produce an artifact: {report}"
    );
    assert_eq!(
        run_code(&artifact, dir.path()),
        Some(20),
        "the borrow must name the element inside the field's array: {report}"
    );
}

// ── (5) a reference to nothing is a defined failure ─────────────────────

const OUT_OF_RANGE: &str = r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرجع اقرأ(&أرقام[5])
}
"#;

#[test]
fn an_out_of_range_element_borrow_fails_at_run_time_not_at_lowering() {
    let dir = tempfile::tempdir().expect("range workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_range.sha", OUT_OF_RANGE);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "the shape is valid; the index is a run-time value: {report}"
    );
    let out = run(&artifact, dir.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "a borrow past the end cannot succeed: {stderr}"
    );
    assert!(
        stderr.contains("out of range"),
        "the runtime must name the defect instead of returning a null referent: {stderr}"
    );
}

// ── (6) shapes outside the served set still fail closed ─────────────────

const NESTED_ELEMENT_BORROW: &str = r#"دالة رئيسية() -> عدد {
    متغير م = [[1, 2], [3, 4]]
    متغير س = &م[0][1]
    أرجع *س
}
"#;

#[test]
fn a_nested_element_borrow_still_refuses_to_produce_an_artifact() {
    let dir = tempfile::tempdir().expect("nested workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_nested.sha", NESTED_ELEMENT_BORROW);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(SYMBOL),
        "`[Index, Index]` has no served slot address yet: {report}"
    );
    assert!(
        !artifact.exists(),
        "an unserved borrow shape must not produce an executable: {report}"
    );
}

const ELEMENT_FIELD_BORROW: &str = r#"هيكل نقطة {
    قيمة: عدد
}
دالة رئيسية() -> عدد {
    متغير نقاط = [نقطة { قيمة: 3 }, نقطة { قيمة: 4 }]
    متغير س = &نقاط[0].قيمة
    أرجع *س
}
"#;

#[test]
fn an_element_field_borrow_still_refuses_to_produce_an_artifact() {
    let dir = tempfile::tempdir().expect("element field workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_field.sha", ELEMENT_FIELD_BORROW);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(SYMBOL),
        "`[Index, Field]` needs a box, which M2 does not serve: {report}"
    );
    assert!(
        !artifact.exists(),
        "an unserved borrow shape must not produce an executable: {report}"
    );
}

// ── (7) the pre-M2 shapes are unchanged ─────────────────────────────────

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
            run_code(&artifact, dir.path()),
            Some(expected),
            "{name}: the callee reads *س through the real borrow: {report}"
        );
    }
}
