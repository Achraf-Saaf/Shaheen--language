// AO-ARENA-AUTOREF-ARG-NO-BORROW-01 (#123) — a `&T` parameter called with a
// place receives a BORROW, not a copy of the value.
//
// Measured 2026-11-05, before the repair (`.temp/verify123/p123_before/`, the
// pre-repair executables are preserved there and re-runnable):
//
// | fixture                                   | pre-repair binary | arena after | legacy after |
// | ----------------------------------------- | ----------------- | ----------- | ------------ |
// | `خذ(ج)` with `س: &عدد` (`ج = 7`)          | SIGSEGV (139)     | 7           | 139 (filed)  |
// | `خذ(&ج)` (explicit)                       | 5                 | 7           | 7            |
// | struct place `خذ(ج)` with `س: &سجل`       | SIGSEGV (139)     | 4           | 139 (filed)  |
// | projected field `عمر(ج.قيمة)` `ن: &عدد`   | —                 | 9           | 139 (filed)  |
// | argument already a reference `خذ(ر)`      | 5                 | 5           | 5            |
// | `&متحرك` place `زِد(ج)`                    | SIGSEGV (139)     | 42          | 139 (filed)  |
//
// The MIR/LLVM evidence for the defect, for `دالة قيمة(ن: &عدد) { ارجع *ن }`
// called as `قيمة(ك)` with `ك = 7` (`.temp/verify123/p123d/`):
//
//   MIR    `Call { args: [Constant(TypeId(0), Int(7))] }`, `borrows: []`
//   LLVM   callee  `define i64 @w_…(i64* %param_0)` with `load i64, i64*`
//          caller  `%tmp_2 = call i64 @w_…(i64 7)`
//   gate   `[GATE-STATS] borrows_checked=0` … `[GATE-REPORT] verdict=Accept`
//   run    exit 139 — the integer 7 was used as an address.
//
// So this was never only a provenance gap: the auto-borrow existed in the type
// rule and nowhere else. Three separate silences made it invisible —
// `pre_register_function_signature` resolved `&T` annotations with
// `resolve_named_type` (no `&` arm), so the registry said `Unknown`; `Unknown`
// is compatible with everything, so the call axis admitted the value instead of
// applying its own auto-borrow rule; and with no rule applied, no `BorrowFact`
// and no `Rvalue::Borrow` were ever minted. The carrier lowered a value copy
// into a pointer parameter and nobody — not the walk, not the Gate — disagreed.
//
// What these cells pin: (1) the value never reaches a pointer parameter
// silently, proved by the program's own return code; (2) the borrow is in the
// canonical table (the Gate counts it and grades it, promise and record both
// real); (3) an argument that already IS a reference is not borrowed twice;
// (4) when the carrier cannot address the place it fails closed instead of
// miscompiling; (5) the legacy route still has the defect and says so here.

use std::fs;
use std::path::Path;
use std::process::Command;

const SCALAR_PLACE: &str = r#"دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    خذ(ج)
    أرجع ج
}
"#;

const EXPLICIT_BORROW: &str = r#"دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = 7
    أرجع خذ(&ج)
}
"#;

const STRUCT_PLACE: &str = r#"هيكل سجل {
    قيمة: عدد,
    اسم: نص
}
دالة خذ(س: &سجل) -> عدد {
    أرجع س.قيمة
}
دالة رئيسية() -> عدد {
    متغير ج = سجل { قيمة: 4, اسم: "طويل_الاسم_للتخصيص" }
    أرجع خذ(ج)
}
"#;

const PROJECTED_FIELD: &str = r#"هيكل سجل {
    قيمة: عدد,
    اسم: نص
}
دالة عمر(ن: &عدد) -> عدد {
    أرجع *ن
}
دالة رئيسية() -> عدد {
    متغير ج = سجل { قيمة: 9, اسم: "طويل_الاسم_للتخصيص" }
    أرجع عمر(ج.قيمة)
}
"#;

const ALREADY_A_REFERENCE: &str = r#"دالة خذ(س: &عدد) -> عدد {
    أرجع *س
}
دالة رئيسية() -> عدد {
    متغير ج = 5
    متغير ر = &ج
    أرجع خذ(ر)
}
"#;

const MUTABLE_PLACE: &str = r#"هيكل عدّاد {
    قيمة: عدد
}
دالة زِد(س: &متحرك عدّاد) {
    س.قيمة = س.قيمة + 1
}
دالة رئيسية() -> عدد {
    متغير ج = عدّاد { قيمة: 41 }
    زِد(ج)
    أرجع ج.قيمة
}
"#;

/// `(*م).قيمة` is a place, but the carrier cannot name its address today, so
/// the auto-borrow is unlowerable — and that must be a refusal, not a value
/// copy. (The `*س = …` statement inside `زِد` is a second, independent arena
/// gap: `AO-ARENA-UNSUPPORTED-ASSIGN`.)
const UNADDRESSABLE_PLACE: &str = r#"هيكل عدّاد {
    قيمة: عدد
}
دالة زِد(س: &متحرك عدد) {
    *س = *س + 1
}
دالة رئيسية() -> عدد {
    متغير ج = 41
    متغير م = &متحرك ج
    زِد((*م).قيمة)
    أرجع ج
}
"#;

fn workspace(dir: &Path, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// The shipping chain: `--arena --dump-gate-report`.
fn arena_report(exe: &str, source: &Path, dir: &Path) -> String {
    let out = Command::new(exe)
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn run(artifact: &Path, dir: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .ok()
        .and_then(|o| o.status.code())
}

// ── (1) behaviour: the address arrives, so the program lives ─────────────

#[test]
fn an_autoborrowed_scalar_place_reaches_the_callee_as_an_address() {
    let dir = tempfile::tempdir().expect("scalar workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "scalar.sha", SCALAR_PLACE);
    let report = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("[GATE-REPORT] verdict=Accept"),
        "a place argument to `&T` is the ratified auto-borrow: {report}"
    );
    let artifact = dir.path().join("output.exe");
    assert!(
        artifact.exists(),
        "an accepted witness must reach codegen: {report}"
    );
    // Pre-repair this binary died with SIGSEGV: `call i64 @w_…(i64 7)` into a
    // `i64*` parameter. `7` is the value the callee must read, not the address.
    assert_eq!(
        run(&artifact, dir.path()),
        Some(7),
        "the borrowed scalar must be read through the pointer, not used as one"
    );
}

#[test]
fn an_explicit_borrow_argument_still_works() {
    let dir = tempfile::tempdir().expect("explicit workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "explicit.sha", EXPLICIT_BORROW);
    let report = arena_report(exe, &src, dir.path());
    let artifact = dir.path().join("output.exe");
    assert!(artifact.exists(), "explicit `&ج` must compile: {report}");
    assert_eq!(
        run(&artifact, dir.path()),
        Some(7),
        "the explicit path is unchanged by the auto-borrow repair"
    );
}

#[test]
fn an_autoborrowed_struct_place_is_addressed_not_copied() {
    let dir = tempfile::tempdir().expect("struct workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "struct.sha", STRUCT_PLACE);
    let report = arena_report(exe, &src, dir.path());
    let artifact = dir.path().join("output.exe");
    assert!(artifact.exists(), "a struct place must compile: {report}");
    assert_eq!(
        run(&artifact, dir.path()),
        Some(4),
        "copying a non-Copy aggregate into a pointer parameter is what crashed this"
    );
}

#[test]
fn an_autoborrowed_projected_field_is_borrowed() {
    let dir = tempfile::tempdir().expect("projected workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "projected.sha", PROJECTED_FIELD);
    let report = arena_report(exe, &src, dir.path());
    let artifact = dir.path().join("output.exe");
    assert!(artifact.exists(), "`عمر(ج.قيمة)` must compile: {report}");
    assert_eq!(run(&artifact, dir.path()), Some(9));
}

#[test]
fn a_mutable_autoborrow_writes_through_to_the_callers_variable() {
    let dir = tempfile::tempdir().expect("mut workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "mut.sha", MUTABLE_PLACE);
    let report = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("[SH-UNI-WALK] verdict=accept"),
        "the auto-borrow of `زِد(ج)` must not be reported as a conflict: {report}"
    );
    let artifact = dir.path().join("output.exe");
    assert!(
        artifact.exists(),
        "the `&متحرك` place must compile: {report}"
    );
    assert_eq!(
        run(&artifact, dir.path()),
        Some(42),
        "41 + 1 written through the auto-borrow must land in the caller's variable"
    );
}

// ── (2) provenance: the borrow is in the canonical table, and served ─────

#[test]
fn the_autoborrow_is_a_canonical_fact_the_gate_grades() {
    let dir = tempfile::tempdir().expect("provenance workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "provenance.sha", SCALAR_PLACE);
    let report = arena_report(exe, &src, dir.path());
    let stats = report
        .lines()
        .find(|line| line.contains("[GATE-STATS]"))
        .unwrap_or_default()
        .to_string();
    // The defect was `borrows_checked=0` for a program that borrows.
    let checked: usize = stats
        .split("borrows_checked=")
        .nth(1)
        .and_then(|tail| tail.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or_default();
    assert!(
        checked >= 1,
        "the auto-borrow must reach the canonical borrow table: {stats}"
    );
    assert!(
        stats.contains("borrow_false_record=0") && stats.contains("borrow_false_promise=0"),
        "the emitted row and the recorded fact must serve each other: {stats}"
    );
}

// ── (3) the rule must not fire twice: a reference value is a value ───────

#[test]
fn an_argument_that_is_already_a_reference_is_not_borrowed_again() {
    let dir = tempfile::tempdir().expect("refvalue workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "refvalue.sha", ALREADY_A_REFERENCE);
    let report = arena_report(exe, &src, dir.path());
    let artifact = dir.path().join("output.exe");
    assert!(
        artifact.exists(),
        "passing `ر: &عدد` must compile: {report}"
    );
    // Borrowing a reference would hand the callee a pointer-to-pointer; reading
    // it as `*س` would return the address, not 5.
    assert_eq!(run(&artifact, dir.path()), Some(5));
}

// ── (4) fail closed rather than miscompile ───────────────────────────────

#[test]
fn an_unaddressable_auto_borrow_argument_is_a_loud_lowering_error() {
    let dir = tempfile::tempdir().expect("unaddressable workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "unaddressable.sha", UNADDRESSABLE_PLACE);
    let report = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("AO-ARENA-AUTOREF-ARG-NO-BORROW-01"),
        "an argument the carrier cannot address must name the gap: {report}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "no executable may escape a value copy into a pointer parameter: {report}"
    );
}

// ── (5) the legacy route still has the defect — filed, not hidden ────────

/// AO-LEGACY-AUTOREF-ARG-NO-BORROW-01 (residual of #123). Measured
/// 2026-11-05: the default route emits the same `call …(i64 7)` into the
/// `i64*` parameter (`.temp/verify123/p123leg/legacy.log`) and its program
/// dies at run time. This cell pins the ABSENCE so the divergence is a
/// measured fact and not a rumour, and so the repair cannot be claimed for a
/// route that never received it.
#[test]
fn legacy_autoborrow_argument_still_crashes_at_runtime() {
    let dir = tempfile::tempdir().expect("legacy workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "legacy.sha", SCALAR_PLACE);
    let out = Command::new(exe)
        .arg(&src)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn legacy route");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let artifact = dir.path().join("output.exe");
    assert!(
        artifact.exists(),
        "the legacy route compiled no exe: {text}"
    );
    assert_ne!(
        run(&artifact, dir.path()),
        Some(7),
        "the legacy auto-borrow was expected to be unfixed; if this cell goes \
         red, AO-LEGACY-AUTOREF-ARG-NO-BORROW-01 is closed and must be retired"
    );
}
