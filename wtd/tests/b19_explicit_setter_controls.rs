// B19 (#68/#21) -- `مصفوفة_عين` الصريحة, the direct indexed setter.
//
// Frozen basis: PREREGISTRATION_B19 (sha 89d2e649…) and its addendum (66efc84f…,
// written after the implementation but before these controls, recording the one
// falsified hypothesis). Measured before B19 on the B18 debug binary (04d7a78e…):
//
//   مصفوفة_عين(م, 0, 7)  -> Accept, "2 indexed stores checked"  (literal init only)
//   مصفوفة_عين(م, 9, 7)  -> Accept, "0 out-of-bounds access(es)"   <-- false negative
//   &م[0] then setter    -> Accept, "0 live-borrow conflict(s)"     <-- false negative
//
// B19 records the canonical call as a `Set` fact in the generic builtin-call path
// of BOTH lowerers, so the existing element-store obligation adjudicates it. No
// gate rule, counter, suffix or MIR schema changes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use shahin::ownership_gate::OGA_ELEMENT_OUT_OF_BOUNDS;

const BORROW_CONFLICT: &str = "OGA-ELEMENT-BORROW-CONFLICT";

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

fn compile(source: &Path, dir: &Path, arena: bool) -> (String, PathBuf) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        command.arg("--arena");
    }
    let out = command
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

fn route(arena: bool) -> &'static str {
    if arena {
        "arena"
    } else {
        "legacy"
    }
}

fn reason_of(report: &str) -> &str {
    report
        .lines()
        .find(|line| line.contains("code=OGA-ELEMENT-BORROW-CONFLICT"))
        .expect("the element obligation must be reported")
}

fn run_code(artifact: &Path, dir: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .expect("run artifact")
        .status
        .code()
}

/// Refused before the ownership gate on Arena: a pre-existing front-end/walk
/// limit, identical on the frozen B18 binary (addendum A3).
fn arena_refuses_before_the_gate(report: &str) {
    assert!(
        report.contains("SH-UNI-WALK] verdict=reject")
            || report.contains("AO-ARENA-ARRAY-LITERAL-DESTINATION")
            || report.contains("فشل تحليل الملكية"),
        "B19: Arena must refuse this shape before the gate, as measured on B18: {report}"
    );
    assert!(
        !report.contains("code=OGA-ELEMENT-BORROW-CONFLICT"),
        "B19: no gate obligation may be claimed when the arena walk refused: {report}"
    );
}

// ── 1. in-bounds setter is now evidence and still accepted ────────────────

const IN_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_عين(م, 0, 7)
    اطبع(م[0])
    أرجع 0
}
"#;

#[test]
fn b19_01_an_in_bounds_setter_is_checked_and_accepted() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("in_bounds_{}.sha", route(arena)),
            IN_BOUNDS,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(artifact.exists(), "B19 {name}: must build: {report}");
        assert!(
            report.contains("[GATE-REPORT] verdict=Accept"),
            "{name}: {report}"
        );
        let reason = reason_of(&report);
        assert!(
            reason.contains("3 indexed stores checked"),
            "B19 {name}: the setter must join the two literal facts: {report}"
        );
        assert!(
            reason.contains("0 out-of-bounds access(es)") && reason.contains("0 evidence gap(s)"),
            "B19 {name}: an in-bounds whole-local setter is clean: {report}"
        );
        assert_eq!(run_code(&artifact, dir.path()), Some(0), "{name}: {report}");
    }
}

// ── 2. an out-of-bounds setter is a static Reject (was Accept) ────────────

const OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_عين(م, 9, 7)
    اطبع("MARKER_UNREACHABLE")
    أرجع 0
}
"#;

#[test]
fn b19_02_an_out_of_bounds_setter_is_rejected() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("oob_{}.sha", route(arena)),
            OUT_OF_BOUNDS,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(
            !artifact.exists(),
            "B19 {name}: a static Reject must not emit an artifact: {report}"
        );
        assert!(
            report.contains("[GATE-REPORT] verdict=Reject"),
            "{name}: {report}"
        );
        assert!(
            report.contains(OGA_ELEMENT_OUT_OF_BOUNDS) && report.contains("index 9"),
            "B19 {name}: the rejection must name the written index: {report}"
        );
    }
}

// ── 3. a dynamic index is checked with no bounds claim ───────────────────

const DYNAMIC_INDEX: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    متغير ف = مصفوفة_طول(م)
    مصفوفة_عين(م, ف, 7)
    أرجع 0
}
"#;

#[test]
fn b19_03_a_dynamic_index_makes_no_bounds_claim() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("dynamic_{}.sha", route(arena)),
            DYNAMIC_INDEX,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(artifact.exists(), "B19 {name}: must build: {report}");
        assert!(
            reason_of(&report).contains("3 indexed stores checked"),
            "{name}: {report}"
        );
        assert!(
            !report.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
            "B19 {name}: an unproven index is never an OOB claim: {report}"
        );
    }
}

// ── 4. a loop index is checked, and (declared) not bounded ───────────────

const LOOP_IN_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2, 3]
    متغير ف = 0
    بينما ف < 3 {
        مصفوفة_عين(م, ف, ف)
        ف = ف + 1
    }
    أرجع 0
}
"#;

const LOOP_BEYOND_LENGTH: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2, 3]
    متغير ف = 0
    بينما ف < 5 {
        مصفوفة_عين(م, ف, ف)
        ف = ف + 1
    }
    أرجع 0
}
"#;

#[test]
fn b19_04_a_loop_setter_is_checked() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("loop_{}.sha", route(arena)),
            LOOP_IN_BOUNDS,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(artifact.exists(), "B19 {name}: must build: {report}");
        assert!(
            report.contains("[GATE-REPORT] verdict=Accept"),
            "{name}: {report}"
        );
        assert!(
            reason_of(&report).contains("4 indexed stores checked"),
            "B19 {name}: the loop-setter call is checked: {report}"
        );
        assert!(
            !report.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
            "{name}: {report}"
        );
    }
}

#[test]
fn b19_05_a_loop_index_is_not_bounded_in_form_one() {
    // PREREGISTRATION_B19 ADDENDUM A1: H4's range half was falsified. Form 1 has
    // no range reasoning (B1b is consumed by Form 2 only), so a loop index is
    // checked and NOT bounded. This pins the measured behaviour as a declared
    // limitation, so it cannot change silently in either direction.
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("loop_beyond_{}.sha", route(arena)),
            LOOP_BEYOND_LENGTH,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(artifact.exists(), "B19 {name}: must build: {report}");
        assert!(
            report.contains("[GATE-REPORT] verdict=Accept"),
            "{name}: {report}"
        );
        assert!(
            reason_of(&report).contains("4 indexed stores checked"),
            "B19 {name}: the call is still evidence: {report}"
        );
        assert!(
            !report.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
            "B19 {name}: Form 1 makes no range claim (addendum A1): {report}"
        );
    }
}

// ── 6. a live borrow of the written element is a conflict ────────────────

const BORROW_SAME: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    متغير س = &م[0]
    مصفوفة_عين(م, 0, 7)
    أرجع *س
}
"#;

const BORROW_OTHER: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    متغير س = &م[1]
    مصفوفة_عين(م, 0, 7)
    أرجع *س
}
"#;

#[test]
fn b19_06_a_live_borrow_of_the_written_element_is_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "borrow_same.sha", BORROW_SAME);
    let (report, artifact) = compile(&src, dir.path(), false);
    assert!(
        !artifact.exists(),
        "B19 legacy: a proven conflict must not emit an artifact: {report}"
    );
    assert!(report.contains("[GATE-REPORT] verdict=Reject"), "{report}");
    assert!(
        report.contains(BORROW_CONFLICT) && reason_of(&report).contains("1 live-borrow conflict"),
        "B19: the setter must see the live borrow it overwrites: {report}"
    );

    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "borrow_same_arena.sha", BORROW_SAME);
    let (report, _) = compile(&src, dir.path(), true);
    arena_refuses_before_the_gate(&report);
}

#[test]
fn b19_07_a_borrow_of_a_different_element_is_disjoint() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "borrow_other.sha", BORROW_OTHER);
    let (report, artifact) = compile(&src, dir.path(), false);
    assert!(artifact.exists(), "B19 legacy: must build: {report}");
    assert!(report.contains("[GATE-REPORT] verdict=Accept"), "{report}");
    assert!(
        reason_of(&report).contains("0 live-borrow conflict(s)"),
        "B19: a different known element is disjoint: {report}"
    );
    // `ارجع *س` returns the borrowed element (2), not success-by-zero.
    assert_eq!(run_code(&artifact, dir.path()), Some(2), "{report}");

    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "borrow_other_arena.sha", BORROW_OTHER);
    let (report, _) = compile(&src, dir.path(), true);
    arena_refuses_before_the_gate(&report);
}

// ── 8. a struct-field base reaches the same canonical shape ──────────────

const STRUCT_FIELD_BASE: &str = r#"هيكل حاوية { بيانات: مصفوفة<عدد> }
دالة رئيسية() -> عدد {
    متغير ح: حاوية = حاوية { بيانات: [1, 2] }
    مصفوفة_عين(ح.بيانات, 0, 7)
    أرجع ح.بيانات[0]
}
"#;

#[test]
fn b19_08_a_struct_field_base_is_checked_through_its_temp() {
    // ADDENDUM A2: measured positive, not a pinned limitation. Lowering copies
    // the field handle into a whole local before the call, so the canonical
    // rule (D57) applies and the write is checked.
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "struct_base.sha", STRUCT_FIELD_BASE);
    let (report, artifact) = compile(&src, dir.path(), false);
    assert!(artifact.exists(), "B19 legacy: must build: {report}");
    assert!(report.contains("[GATE-REPORT] verdict=Accept"), "{report}");
    assert!(
        reason_of(&report).contains("3 indexed stores checked"),
        "B19: the struct-field setter is checked through its temp: {report}"
    );

    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "struct_base_arena.sha", STRUCT_FIELD_BASE);
    let (report, _) = compile(&src, dir.path(), true);
    arena_refuses_before_the_gate(&report);
}

// ── 9. exactly one fact per canonical call ───────────────────────────────

const SETTER_ONLY: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_جديدة(2)
    مصفوفة_عين(م, 1, 9)
    أرجع م[1]
}
"#;

#[test]
fn b19_09_one_setter_records_exactly_one_fact() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("setter_only_{}.sha", route(arena)),
            SETTER_ONLY,
        );
        let (report, artifact) = compile(&src, dir.path(), arena);
        let name = route(arena);
        assert!(artifact.exists(), "B19 {name}: must build: {report}");
        assert!(
            report.contains("[GATE-REPORT] verdict=Accept"),
            "{name}: {report}"
        );
        assert!(
            reason_of(&report).contains("1 indexed stores checked"),
            "B19 {name}: one call, one fact, no duplicate (D58): {report}"
        );
    }
}

// ── 10. no setter => byte-identical B18 reason ───────────────────────────

const NO_SETTER: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    م[0] = 5
    أرجع م[1]
}
"#;

#[test]
fn b19_10_a_program_without_a_setter_keeps_the_b18_reason() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let src = workspace(
            dir.path(),
            &format!("no_setter_{}.sha", route(arena)),
            NO_SETTER,
        );
        let (report, _) = compile(&src, dir.path(), arena);
        let name = route(arena);
        let reason = reason_of(&report);
        assert!(
            reason.contains("3 indexed stores checked")
                && !reason.contains("nested")
                && !reason.contains("release"),
            "B19 {name}: a program without a setter keeps the B18 reason: {reason}"
        );
    }
}
