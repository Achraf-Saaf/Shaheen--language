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
const ELEMENT_BORROW_CONFLICT: &str = "OGA-ELEMENT-BORROW-CONFLICT";
const ELEMENT_OUT_OF_BOUNDS: &str = "OGA-ELEMENT-OUT-OF-BOUNDS";
const ARENA_BORROW_PLACE_UNNAMEABLE: &str = "AO-ARENA-BORROW-PLACE-UNNAMEABLE-01";
const ARENA_ELEMENT_STORE_PLACE_UNNAMEABLE: &str = "AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE";
const ARENA_INDEX_OWNED_VALUE_CONTEXT: &str = "AO-ARENA-INDEX-OWNED-VALUE-CONTEXT";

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

#[test]
fn direct_element_store_is_rejected_while_mutable_borrow_is_live() {
    let dir = tempfile::tempdir().expect("borrowed element store workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "borrowed_element_store.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    كلمات[0] = "ت"
    اطبع(*س)
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "the ownership gate must reject a direct store that overlaps a live element borrow: {report}"
    );
    assert!(
        !artifact.exists(),
        "a conflicting direct element store must not emit an artifact: {report}"
    );
}

#[test]
fn direct_element_store_after_last_borrow_use_is_allowed() {
    let dir = tempfile::tempdir().expect("ended element borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "ended_element_borrow_store.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    اطبع(*س)
    كلمات[0] = "ت"
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "the NLL-dead borrow must not block a later element store: {report}"
    );
}

#[test]
fn direct_store_to_a_different_constant_index_is_allowed_during_borrow() {
    let dir = tempfile::tempdir().expect("disjoint element workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "disjoint_element_store.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    كلمات[1] = "ت"
    اطبع(*س)
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "a known-disjoint constant index must not conflict with the live borrow: {report}"
    );
}

#[test]
fn direct_store_with_unknown_index_is_rejected_during_borrow() {
    let dir = tempfile::tempdir().expect("dynamic element workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "dynamic_element_store.sha",
        r#"دالة حدّث(ك: عدد, م: عدد) -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[ك])
    كلمات[م] = "ت"
    اطبع(*س)
    أرجع 0
}
دالة رئيسية() -> عدد {
    أرجع حدّث(0, 1)
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "unknown dynamic indices may alias and must be treated conservatively: {report}"
    );
    assert!(
        !artifact.exists(),
        "a potentially overlapping dynamic store must not emit an artifact: {report}"
    );
}

#[test]
fn structural_array_mutation_is_rejected_while_element_borrow_is_live() {
    let dir = tempfile::tempdir().expect("structural mutation workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "structural_element_mutation.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    مصفوفة_أضف(كلمات, "ت")
    اطبع(*س)
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "a push may reallocate storage and must conflict with a live element borrow: {report}"
    );
    assert!(
        !artifact.exists(),
        "a potentially invalidating array mutation must not emit an artifact: {report}"
    );
}

#[test]
fn arena_structural_array_mutation_is_rejected_while_element_borrow_is_live() {
    let dir = tempfile::tempdir().expect("arena structural mutation workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_structural_element_mutation.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    مصفوفة_أضف(كلمات, "ت")
    اطبع(*س)
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena", "--force"]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "Arena must send structural mutations through the shared ownership gate: {report}"
    );
    assert!(
        !artifact.exists(),
        "Arena must not emit code that may invalidate a live element borrow: {report}"
    );
}

#[test]
fn structural_array_mutation_after_last_borrow_use_is_allowed() {
    let dir = tempfile::tempdir().expect("ended structural borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "ended_structural_element_borrow.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    اطبع(*س)
    مصفوفة_أضف(كلمات, "ت")
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "NLL must permit structural mutation after the borrow's last use: {report}"
    );
}

#[test]
fn arena_structural_array_mutation_after_last_borrow_use_is_allowed() {
    let dir = tempfile::tempdir().expect("arena ended structural borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_ended_structural_element_borrow.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    اطبع(*س)
    مصفوفة_أضف(كلمات, "ت")
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena NLL must allow mutation after the borrow's last use: {report}"
    );
}

#[test]
fn element_store_after_branch_local_last_borrow_use_is_allowed() {
    let dir = tempfile::tempdir().expect("branch-ended element borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "branch_ended_element_borrow.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    إذا صح {
        اطبع(*س)
    }
    كلمات[0] = "ت"
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "NLL must end a borrow whose last use is inside a branch: {report}"
    );
}

#[test]
fn element_store_in_branch_is_rejected_if_borrow_is_used_after_join() {
    let dir = tempfile::tempdir().expect("branch-live element borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "branch_live_element_borrow.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = ["أ", "ب"]
    متغير س = &متحرك (كلمات[0])
    إذا صح {
        كلمات[0] = "ت"
    }
    اطبع(*س)
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "a borrow live across the branch join must conflict with the store: {report}"
    );
    assert!(
        !artifact.exists(),
        "the conflicting branch store must not emit an artifact: {report}"
    );
}

#[test]
fn element_store_rejects_borrow_created_in_branch_and_used_after_join() {
    let dir = tempfile::tempdir().expect("branch-created borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "branch_created_live_element_borrow.sha",
        r#"دالة تحديث(شرط: منطقي) -> عدد {
    متغير أرقام = [10, 20]
    متغير ر = &متحرك (أرقام[1])
    إذا (شرط) {
        ر = &متحرك (أرقام[0])
    }
    أرقام[0] = 99
    أرجع *ر
}
دالة رئيسية() -> عدد {
    أرجع تحديث(صح)
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "a branch-created borrow that remains live after the join must conflict with the store: {report}"
    );
    assert!(
        !artifact.exists(),
        "the conflicting store must not emit an artifact: {report}"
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

// ── (5) statically invalid element accesses fail at the ownership gate ──

const OUT_OF_RANGE: &str = r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرجع اقرأ(&أرقام[5])
}
"#;

#[test]
fn a_statically_out_of_range_element_borrow_is_rejected_by_the_gate() {
    let dir = tempfile::tempdir().expect("range workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "element_range.sha", OUT_OF_RANGE);
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_OUT_OF_BOUNDS),
        "the gate must reject a constant index outside a known array length: {report}"
    );
    assert!(
        !artifact.exists(),
        "statically invalid borrows must not reach code generation: {report}"
    );
}

#[test]
fn a_statically_out_of_range_element_store_is_rejected_by_the_gate() {
    let dir = tempfile::tempdir().expect("range store workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "element_store_range.sha",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرقام[5] = 30
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        report.contains(ELEMENT_OUT_OF_BOUNDS),
        "the gate must reject a constant store outside a known array length: {report}"
    );
    assert!(
        !artifact.exists(),
        "statically invalid stores must not reach code generation: {report}"
    );
}

#[test]
fn arena_statically_out_of_range_element_store_is_rejected_by_the_gate() {
    let dir = tempfile::tempdir().expect("arena range store workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_element_store_range.sha",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرقام[5] = 30
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena", "--force"]);

    assert!(
        report.contains(ELEMENT_OUT_OF_BOUNDS),
        "Arena must send a proven invalid store to the shared ownership gate: {report}"
    );
    assert!(
        !artifact.exists(),
        "Arena must not emit code for a statically invalid store: {report}"
    );
}

#[test]
fn an_unknown_out_of_range_borrow_still_fails_the_runtime_check() {
    let dir = tempfile::tempdir().expect("dynamic range workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "dynamic_element_range.sha",
        r#"دالة اقرأ(س: &عدد) -> عدد {
    أرجع *س
}
دالة مؤشر_غير_معروف() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرجع اقرأ(&أرقام[مؤشر_غير_معروف()])
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "an index the gate cannot prove must retain the runtime check: {report}"
    );
    let out = run(&artifact, dir.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "a dynamic borrow outside the array must fail: {stderr}"
    );
    assert!(
        stderr.contains("out of range"),
        "the runtime must report the invalid dynamic index: {stderr}"
    );
}

#[test]
fn an_unknown_out_of_range_store_fails_the_runtime_check() {
    let dir = tempfile::tempdir().expect("dynamic range store workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "dynamic_element_store_range.sha",
        r#"دالة مؤشر_غير_معروف() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرقام[مؤشر_غير_معروف()] = 30
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &[]);

    assert!(
        artifact.exists(),
        "the gate cannot prove the result of an opaque call; runtime checking is mandatory: {report}"
    );
    let out = run(&artifact, dir.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "a dynamic out-of-range write must not become a silent no-op: {stderr}"
    );
    assert!(
        stderr.contains("out of bounds"),
        "the runtime must report an invalid dynamic store: {stderr}"
    );
}

#[test]
fn arena_unknown_out_of_range_read_fails_the_runtime_check() {
    let dir = tempfile::tempdir().expect("arena dynamic read range workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_dynamic_element_read_range.sha",
        r#"دالة مؤشر_غير_معروف() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرجع أرقام[مؤشر_غير_معروف()]
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena must retain the runtime check for an opaque read index: {report}"
    );
    let out = run(&artifact, dir.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "an Arena dynamic out-of-range read must fail: {stderr}"
    );
    assert!(
        stderr.contains("out of bounds"),
        "the runtime must report the invalid Arena read index: {stderr}"
    );
}

#[test]
fn arena_unknown_out_of_range_store_fails_the_runtime_check() {
    let dir = tempfile::tempdir().expect("arena dynamic store range workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_dynamic_element_store_range.sha",
        r#"دالة مؤشر_غير_معروف() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    متغير أرقام = [10, 20]
    أرقام[مؤشر_غير_معروف()] = 30
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena must retain the runtime check for an opaque store index: {report}"
    );
    let out = run(&artifact, dir.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "an Arena dynamic out-of-range store must fail: {stderr}"
    );
    assert!(
        stderr.contains("out of bounds"),
        "the runtime must report the invalid Arena store index: {stderr}"
    );
}

#[test]
fn arena_index_store_and_read_use_the_array_runtime() {
    let dir = tempfile::tempdir().expect("arena indexed read workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_element_read.sha",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [0]
    أرقام[0] = 42
    أرجع أرقام[0]
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena should lower indexed stores and reads through the array runtime: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(42),
        "Arena indexed reads must preserve the stored value: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn arena_direct_index_store_conflicts_with_a_live_element_borrow() {
    let dir = tempfile::tempdir().expect("arena indexed borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_live_element_store.sha",
        r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
خارجي دالة مصفوفة_عين(م: &مصفوفة<عدد>, مؤشر: عدد, قيمة: عدد)
دالة رئيسية() -> عدد {
    غير_آمن {
        متغير أرقام = مصفوفة_جديدة(1)
        مصفوفة_عين(أرقام, 0, 10)
        متغير س = &متحرك (أرقام[0])
        أرقام[0] = 42
        أرجع *س
    }
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena", "--force"]);

    assert!(
        report.contains(ELEMENT_BORROW_CONFLICT),
        "the shared ownership gate must reject an Arena store through a live element borrow: {report}"
    );
    assert!(
        !artifact.exists(),
        "a conflicting Arena element store must not emit an artifact: {report}"
    );
}

#[test]
fn arena_store_to_a_different_constant_index_is_allowed_during_borrow() {
    let dir = tempfile::tempdir().expect("arena disjoint indexed store workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_disjoint_element_store.sha",
        r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
دالة رئيسية() -> عدد {
    غير_آمن {
        متغير أرقام = مصفوفة_جديدة(2)
        أرقام[0] = 10
        أرقام[1] = 20
        متغير س = &متحرك (أرقام[0])
        أرقام[1] = 42
        أرجع *س
    }
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "distinct constant indices must remain disjoint on the Arena route: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(10),
        "a disjoint store must preserve the borrowed slot: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn arena_element_store_after_last_borrow_use_is_allowed() {
    let dir = tempfile::tempdir().expect("arena ended indexed borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_ended_element_borrow.sha",
        r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
دالة رئيسية() -> عدد {
    غير_آمن {
        متغير أرقام = مصفوفة_جديدة(1)
        أرقام[0] = 10
        متغير س = &متحرك (أرقام[0])
        متغير قديم = *س
        أرقام[0] = 42
        أرجع أرقام[0] + قديم
    }
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena NLL must end the borrow after its last indexed use: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(52),
        "the post-borrow store must update the slot: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn arena_string_element_store_and_read_keep_independent_ownership() {
    let dir = tempfile::tempdir().expect("arena string element workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_string_element_copy.sha",
        r#"دالة رئيسية() -> عدد {
    متغير كلمات = [""]
    كلمات[0] = "abc"
    متغير نسخة = كلمات[0]
    أرجع 0
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena should preserve the deep-copy ownership of string elements: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "the array slot and indexed read must own independent copies: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn arena_element_borrow_reads_the_indexed_slot() {
    let dir = tempfile::tempdir().expect("arena indexed borrow read workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_element_borrow_read.sha",
        r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
دالة رئيسية() -> عدد {
    غير_آمن {
        متغير أرقام = مصفوفة_جديدة(1)
        أرقام[0] = 42
        متغير س = &أرقام[0]
        أرجع *س
    }
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena should lower an element borrow to a real indexed place: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(42),
        "the borrowed Arena slot must retain its value: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn arena_mutable_element_borrow_writes_the_slot() {
    let dir = tempfile::tempdir().expect("arena mutable element borrow workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_mutable_element_borrow.sha",
        r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
دالة رئيسية() -> عدد {
    غير_آمن {
        متغير أرقام = مصفوفة_جديدة(1)
        أرقام[0] = 10
        متغير س = &متحرك (أرقام[0])
        *س = 42
        أرجع أرقام[0]
    }
}
"#,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        artifact.exists(),
        "Arena should permit writes through an exclusive element borrow: {report}"
    );
    let out = run(&artifact, dir.path());
    assert_eq!(
        out.status.code(),
        Some(42),
        "the mutable borrow must update the original slot: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ── (6) shapes outside the served set still fail closed ─────────────────

const NESTED_ELEMENT_BORROW: &str = r#"دالة رئيسية() -> عدد {
    متغير صف = [1, 2]
    متغير م = [صف]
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

#[test]
fn an_arena_nested_element_borrow_still_refuses_to_produce_an_artifact() {
    let dir = tempfile::tempdir().expect("arena nested workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "arena_element_nested.sha",
        NESTED_ELEMENT_BORROW,
    );
    let (report, artifact) = compile(exe, &src, dir.path(), &["--arena"]);

    assert!(
        report.contains(ARENA_BORROW_PLACE_UNNAMEABLE),
        "Arena must reject the nested borrow because it cannot name the indexed place: {report}"
    );
    assert!(
        !artifact.exists(),
        "Arena must not emit code for an unserved nested element borrow: {report}"
    );
}

#[test]
fn nested_owned_element_reads_work_on_legacy_and_fail_closed_on_arena() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير صف = ["أ", "ب"]
    متغير م = [صف]
    متغير س = م[0][0]
    اطبع(س)
    أرجع 0
}
"#;

    let exe = env!("CARGO_BIN_EXE_shahin");
    let legacy_dir = tempfile::tempdir().expect("legacy nested owned read workspace");
    let legacy_src = workspace(legacy_dir.path(), "legacy_nested_owned_read.sha", source);
    let (legacy_report, legacy_artifact) = compile(exe, &legacy_src, legacy_dir.path(), &[]);
    assert!(
        legacy_artifact.exists(),
        "Legacy's established nested deep-copy path must remain available: {legacy_report}"
    );
    let output = run(&legacy_artifact, legacy_dir.path());
    assert_eq!(
        output.status.code(),
        Some(0),
        "Legacy nested owned reads must execute cleanly: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output
            .stdout
            .windows("أ".len())
            .any(|bytes| bytes == "أ".as_bytes()),
        "Legacy nested indexing must print the selected inner element: {}",
        String::from_utf8_lossy(&output.stdout)
    );

    let arena_dir = tempfile::tempdir().expect("Arena nested owned read workspace");
    let arena_src = workspace(arena_dir.path(), "arena_nested_owned_read.sha", source);
    let (arena_report, arena_artifact) = compile(exe, &arena_src, arena_dir.path(), &["--arena"]);
    assert!(
        arena_report.contains(ARENA_INDEX_OWNED_VALUE_CONTEXT),
        "Arena must identify that the nested owned read has no direct deep-copy destination: {arena_report}"
    );
    assert!(
        !arena_artifact.exists(),
        "Arena must not materialize a nested owned value without a complete copy/drop path: {arena_report}"
    );
}

#[test]
fn arena_nested_element_store_fails_closed() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير صف = ["أ", "ب"]
    متغير م = [صف]
    م[0][0] = "ت"
    اطبع(م[0][0])
    أرجع 0
}
"#;

    let exe = env!("CARGO_BIN_EXE_shahin");
    let legacy_dir = tempfile::tempdir().expect("legacy nested store workspace");
    let legacy_src = workspace(legacy_dir.path(), "legacy_nested_element_store.sha", source);
    let (legacy_report, legacy_artifact) = compile(exe, &legacy_src, legacy_dir.path(), &[]);
    assert!(
        legacy_artifact.exists(),
        "Legacy's established nested element store must remain available: {legacy_report}"
    );
    let output = run(&legacy_artifact, legacy_dir.path());
    assert_eq!(
        output.status.code(),
        Some(0),
        "Legacy nested element store must run cleanly: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output
            .stdout
            .windows("ت".len())
            .any(|bytes| bytes == "ت".as_bytes()),
        "Legacy nested element store must be visible to subsequent reads: {}",
        String::from_utf8_lossy(&output.stdout)
    );

    let arena_dir = tempfile::tempdir().expect("Arena nested store workspace");
    let arena_src = workspace(arena_dir.path(), "arena_nested_element_store.sha", source);
    let (report, artifact) = compile(exe, &arena_src, arena_dir.path(), &["--arena"]);

    assert!(
        report.contains(ARENA_ELEMENT_STORE_PLACE_UNNAMEABLE),
        "Arena must reject the nested write because it cannot resolve the inner array place: {report}"
    );
    assert!(
        !artifact.exists(),
        "Arena must not lower a nested element store without an inner-container ownership fact: {report}"
    );
}

#[test]
fn force_does_not_bypass_nested_arena_index_barriers() {
    let cases = [
        (
            "borrow",
            r#"دالة رئيسية() -> عدد {
    متغير صف = [1, 2]
    متغير م = [صف]
    متغير س = &م[0][1]
    أرجع *س
}
"#,
            ARENA_BORROW_PLACE_UNNAMEABLE,
        ),
        (
            "read",
            r#"دالة رئيسية() -> عدد {
    متغير صف = ["أ", "ب"]
    متغير م = [صف]
    متغير س = م[0][0]
    أرجع 0
}
"#,
            ARENA_INDEX_OWNED_VALUE_CONTEXT,
        ),
        (
            "store",
            r#"دالة رئيسية() -> عدد {
    متغير صف = ["أ", "ب"]
    متغير م = [صف]
    م[0][0] = "ت"
    أرجع 0
}
"#,
            ARENA_ELEMENT_STORE_PLACE_UNNAMEABLE,
        ),
    ];

    let exe = env!("CARGO_BIN_EXE_shahin");
    for (name, source, expected_diagnostic) in cases {
        let dir = tempfile::tempdir().expect("forced nested Arena workspace");
        let src = workspace(
            dir.path(),
            &format!("arena_forced_nested_{name}.sha"),
            source,
        );
        let (report, artifact) = compile(exe, &src, dir.path(), &["--arena", "--force"]);

        assert!(
            report.contains(expected_diagnostic),
            "forced Arena {name} must retain its precise fail-closed diagnostic: {report}"
        );
        assert!(
            !artifact.exists(),
            "--force must not produce an artifact for unsupported nested Arena {name}: {report}"
        );
    }
}

// B17 (#68, D41-D44): the canonical whole-local release carries a public
// ownership signature now, so BOTH routes build it and the program runs. The
// fail-closed property this pin has always guarded moved to the two shapes
// below: a release the analysis cannot model, and a use of the released place.
// (Restated per PREREGISTRATION_B17_PIN_ADDENDUM; nothing was deleted.)
#[test]
fn array_release_reaches_the_gate_on_both_routes() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    أرجع 0
}
"#;

    for (name, flags) in [("legacy", &[][..]), ("arena", &["--arena"][..])] {
        let dir = tempfile::tempdir().expect("array release workspace");
        let exe = env!("CARGO_BIN_EXE_shahin");
        let src = workspace(dir.path(), &format!("{name}_array_release.sha"), source);
        let (report, artifact) = compile(exe, &src, dir.path(), flags);

        assert!(
            artifact.exists(),
            "{name} must accept a canonical whole-local array release: {report}"
        );
        assert_eq!(
            run_code(&artifact, dir.path()),
            Some(0),
            "{name}: the released program must run: {report}"
        );
    }
}

#[test]
fn an_unmodelled_array_release_still_produces_no_artifact() {
    let source = r#"دالة حرر_مصفوفة(أ: مصفوفة) {
    مصفوفة_حرر(أ)
}
دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    حرر_مصفوفة(أرقام)
    أرجع 0
}
"#;

    for (name, flags) in [("legacy", &[][..]), ("arena", &["--arena"][..])] {
        let dir = tempfile::tempdir().expect("parameter release workspace");
        let exe = env!("CARGO_BIN_EXE_shahin");
        let src = workspace(dir.path(), &format!("{name}_param_release.sha"), source);
        let (report, artifact) = compile(exe, &src, dir.path(), flags);

        assert!(
            !artifact.exists(),
            "{name} must keep a borrowed-parameter release fail-closed: {report}"
        );
        assert!(
            report.contains("OGA-RELEASE-UNMODELED"),
            "{name}: the refusal must name the unmodelled shape: {report}"
        );
    }
}

#[test]
fn a_release_followed_by_a_use_still_produces_no_artifact() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    متغير ن = مصفوفة_طول(أرقام)
    أرجع ن
}
"#;

    for (name, flags) in [("legacy", &[][..]), ("arena", &["--arena"][..])] {
        let dir = tempfile::tempdir().expect("use after release workspace");
        let exe = env!("CARGO_BIN_EXE_shahin");
        let src = workspace(dir.path(), &format!("{name}_use_after_release.sha"), source);
        let (report, artifact) = compile(exe, &src, dir.path(), flags);

        assert!(
            !artifact.exists(),
            "{name} must keep use-after-release fail-closed: {report}"
        );
        assert!(
            report.contains("OGA-UAM-USE"),
            "{name}: the refusal must name the released place: {report}"
        );
    }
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
