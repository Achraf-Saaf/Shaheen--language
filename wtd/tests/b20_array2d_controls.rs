//! B20 (#68/#21) — ten controls for the true 2D array surface.
//!
//! Frozen basis: `PREREGISTRATION_B20.md` (`b858aded…`) and its addendum
//! (`PREREGISTRATION_B20_ADDENDUM.md`), both written before this file. Every
//! control runs on **both** front ends; the two must agree.
//!
//! What the slice proves: `مصفوفة_ثنائية_عيّن` is a gate candidate, and its two
//! bounds are decided against the **declared shape of its allocation site**
//! (`shahin_array2d_new(rows, cols)`, whose header stores both dimensions) — never
//! against a runtime read. This is the element-length authority B18 refused to
//! invent for a nested 1D row, where no such site exists.

use std::fs;
use std::process::{Command, Output};

struct Compilation {
    output: Output,
    text: String,
}

fn compile(source_text: &str, name: &str, arena: bool) -> (tempfile::TempDir, Compilation) {
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join(name);
    fs::write(&source, source_text).expect("write source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source)
        .args(["--stop-after", "mir", "--dump-gate-report"]);
    if arena {
        command.arg("--arena");
    }
    let output = command
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path())
        .output()
        .expect("run Shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (dir, Compilation { output, text })
}

fn run(source_text: &str, name: &str) -> (i32, String) {
    run_with_route(source_text, name, false)
}

fn run_with_route(source_text: &str, name: &str, arena: bool) -> (i32, String) {
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join(name);
    fs::write(&source, source_text).expect("write source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command.arg(&source);
    if arena {
        command.arg("--arena");
    }
    let output = command
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path())
        .output()
        .expect("run Shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code().unwrap_or(-1), text)
}

fn verdict(text: &str) -> String {
    text.lines()
        .find(|line| line.starts_with("[GATE-REPORT]"))
        .unwrap_or("")
        .to_owned()
}

fn element_reason(text: &str) -> String {
    text.lines()
        .find(|line| line.starts_with("[GATE-OBL]") && line.contains("OGA-ELEMENT-BORROW-CONFLICT"))
        .unwrap_or("")
        .to_owned()
}

fn count_in_reason(reason: &str, field: &str) -> i64 {
    // "[GATE-OBL] ... reason=2 indexed stores checked, 0 ..."
    let reason = reason.split("reason=").nth(1).unwrap_or(reason);
    reason
        .split(',')
        .find_map(|part| {
            let part = part.trim();
            let pieces: Vec<&str> = part.split_whitespace().collect();
            if pieces.len() >= 2 && part.contains(field) {
                pieces[0].parse::<i64>().ok()
            } else {
                None
            }
        })
        .unwrap_or(-1)
}

const IN_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 7)
    مصفوفة_ثنائية_عيّن(م, 1, 2, 4)
    اطبع(مصفوفة_ثنائية_احصل(م, 1, 2))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ROW_OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 2, 0, 7)
    أرجع 0
}
"#;

const COLUMN_OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 0, 3, 7)
    أرجع 0
}
"#;

const RUNTIME_ROW: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, مصفوفة_ثنائية_صفوف(م) - 1, 0, 7)
    أرجع 0
}
"#;

const LOOP_WRITES: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    متغير ص = 0
    بينما ص < 2 {
        متغير ع = 0
        بينما ع < 3 {
            مصفوفة_ثنائية_عيّن(م, ص, ع, ص + ع)
            ع = ع + 1
        }
        ص = ص + 1
    }
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const VARIABLE_SHAPE: &str = r#"دالة رئيسية() -> عدد {
    متغير صفوف = 2
    متغير أعمدة = 3
    متغير م = مصفوفة_ثنائية_جديدة(صفوف, أعمدة)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 7)
    أرجع 0
}
"#;

const SET_AFTER_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 7)
    أرجع 0
}
"#;

const EIGHT_WRITES: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 1)
    مصفوفة_ثنائية_عيّن(م, 0, 1, 2)
    مصفوفة_ثنائية_عيّن(م, 0, 2, 3)
    مصفوفة_ثنائية_عيّن(م, 1, 0, 4)
    مصفوفة_ثنائية_عيّن(م, 1, 1, 5)
    مصفوفة_ثنائية_عيّن(م, 1, 2, 6)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 10)
    مصفوفة_ثنائية_عيّن(م, 1, 2, 60)
    أرجع 0
}
"#;

const READS_ARE_NOT_AUTHORITY: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    اطبع(مصفوفة_ثنائية_صفوف(م))
    اطبع(مصفوفة_ثنائية_أعمدة(م))
    مصفوفة_ثنائية_عيّن(م, 2, 0, 7)
    أرجع 0
}
"#;

const ONE_DIMENSIONAL: &str = r#"هيكل نقطة { قيمة: عدد }
دالة رئيسية() -> عدد {
    متغير م = [1, 2]
    م[0] = 3
    مصفوفة_عين(م, 1, 4)
    أرجع 0
}
"#;

#[test]
fn b20_01_an_in_bounds_store_is_checked_and_accepted() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(IN_BOUNDS, "b20_01.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            compiled.output.status.success(),
            "b20_01 {route}: {}",
            compiled.text
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            2,
            "{route}: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "evidence gap(s)"),
            0,
            "{route}: {reason}"
        );
    }
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (code, output) = run_with_route(IN_BOUNDS, "b20_01_run.sha", arena);
        assert_eq!(code, 0, "{route}: {output}");
        assert!(
            !output.contains("Runtime ABI Verification Errors"),
            "{route}: runtime declarations must match the registry ABI: {output}"
        );
        assert!(
            output.contains("4"),
            "{route}: the stored value must be read back: {output}"
        );
    }
}

#[test]
fn b20_02_a_row_outside_the_declared_rows_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(ROW_OUT_OF_BOUNDS, "b20_02.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}"
        );
        assert!(
            compiled.text.contains("OGA-ELEMENT-OUT-OF-BOUNDS"),
            "{route}"
        );
        assert!(
            compiled.text.contains("row index 2") && compiled.text.contains("2x3"),
            "{route}: the diagnostic must name the axis, the index and the shape:\n{}",
            compiled.text
        );
        assert_eq!(
            count_in_reason(&element_reason(&compiled.text), "out-of-bounds access(es)"),
            1,
            "{route}"
        );
    }
}

#[test]
fn b20_03_a_column_outside_the_declared_columns_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(COLUMN_OUT_OF_BOUNDS, "b20_03.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}"
        );
        assert!(
            compiled.text.contains("column index 3") && compiled.text.contains("2x3"),
            "{route}:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b20_04_a_runtime_row_makes_no_bounds_claim() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(RUNTIME_ROW, "b20_04.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            1,
            "{route}: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "out-of-bounds access(es)"),
            0,
            "{route}: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "evidence gap(s)"),
            0,
            "{route}: {reason}"
        );
    }
    // The row is valid at run time; a correct compiler still runs it.
    let (code, _output) = run(RUNTIME_ROW, "b20_04_run.sha");
    assert_eq!(code, 0);
}

#[test]
fn b20_05_a_loop_store_is_checked_without_a_static_bound() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(LOOP_WRITES, "b20_05.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            1,
            "{route}: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "out-of-bounds access(es)"),
            0,
            "{route}: {reason}"
        );
    }
    let (code, _output) = run(LOOP_WRITES, "b20_05_run.sha");
    assert_eq!(code, 0);
}

#[test]
fn b20_06_non_constant_dimensions_give_no_authority() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(VARIABLE_SHAPE, "b20_06.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            1,
            "{route}: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "out-of-bounds access(es)"),
            0,
            "{route}: a shape chosen at run time is not an authority: {reason}"
        );
    }
}

#[test]
fn b20_07_a_store_after_the_release_is_pinned_at_the_measured_behaviour_of_b21() {
    // B20 addendum A1.2 pinned `Accept` because the release obligations were
    // stated over `shahin_array_free` only. B21 (`PREREGISTRATION_B21.md` D69,
    // addendum A1) puts `shahin_array2d_free` into the same list, so the same
    // program is a use after free now. The control keeps its two routes and its
    // fixture; only the pinned verdict moves, and `b21_09` re-states it inside
    // B21. Nothing here is weakened: the shape is still compiled and judged.
    for arena in [false, true] {
        let (_dir, compiled) = compile(SET_AFTER_FREE, "b20_07.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: a store after the release is a use after free:
{}",
            compiled.text
        );
        assert!(compiled.text.contains("OGA-UAM-USE"), "{route}");
    }
}

#[test]
fn b20_08_every_store_records_exactly_one_fact() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(EIGHT_WRITES, "b20_08.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            8,
            "{route}: one fact per call, no double count: {reason}"
        );
        assert_eq!(
            count_in_reason(&reason, "evidence gap(s)"),
            0,
            "{route}: {reason}"
        );
    }
}

#[test]
fn b20_09_dimension_reads_do_not_grant_authority() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READS_ARE_NOT_AUTHORITY, "b20_09.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: reads are runtime values, the allocation site is the authority"
        );
        assert!(compiled.text.contains("row index 2"), "{route}");
    }
}

#[test]
fn b20_10_a_one_dimensional_program_keeps_the_b19_reason() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(ONE_DIMENSIONAL, "b20_10.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        // A1.5: two literal-init facts + the direct `م[0]=3` + the explicit
        // setter = 4. The preregistration wrote 3 by copying B19's fixture,
        // which had no explicit setter; the measurement is 4.
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            4,
            "{route}: {reason}"
        );
        assert!(!compiled.text.contains("2D element store"), "{route}");
    }
}
