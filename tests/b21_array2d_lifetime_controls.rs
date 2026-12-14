//! B21 (#68/#21) — ten controls for the 2D handle's lifetime and its reads.
//!
//! Frozen basis: `PREREGISTRATION_B21.md` (`90223369…`) and its addendum
//! (`PREREGISTRATION_B21_ADDENDUM.md`, `4804c9bf…`), both written before this
//! file. Every control runs on **both** front ends; the two must agree.
//!
//! What the slice proves: the raw 2D handle now names one allocation anchor. The
//! release primitive retires it (and every copy alias of it), a later read, store
//! or dimension query is a use after free, and `مصفوفة_ثنائية_احصل` is bounded by
//! the same declared shape as the store — without earning store credit.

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
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join(name);
    fs::write(&source, source_text).expect("write source");
    let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&source)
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

/// The integer after `needle` on the element obligation line.
fn after_element(text: &str, needle: &str) -> i64 {
    let reason = element_reason(text);
    let Some(rest) = reason.split(needle).nth(1) else {
        return -1;
    };
    rest.split_whitespace()
        .next()
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(-1)
}

fn release_candidates(text: &str) -> i64 {
    after_element(text, "release candidates=")
}

fn count_in_reason(reason: &str, field: &str) -> i64 {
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

/// `, 2d reads checked=N out-of-bounds=M` → (N, M); (-1, -1) when absent.
fn read_counts(text: &str) -> (i64, i64) {
    let reason = element_reason(text);
    let Some(rest) = reason.split("2d reads checked=").nth(1) else {
        return (-1, -1);
    };
    let checked = rest
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(-1);
    let out_of_bounds = rest
        .split("out-of-bounds=")
        .nth(1)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(-1);
    (checked, out_of_bounds)
}

const READ_THEN_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 1, 2, 4)
    اطبع(مصفوفة_ثنائية_احصل(م, 1, 2))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const READ_AFTER_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    أرجع 0
}
"#;

const DOUBLE_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ALIAS_READ_AFTER_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ن = م
    مصفوفة_ثنائية_حرر(م)
    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))
    أرجع 0
}
"#;

const READ_ROW_OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    اطبع(مصفوفة_ثنائية_احصل(م, 2, 0))
    أرجع 0
}
"#;

const READ_COLUMN_OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 3))
    أرجع 0
}
"#;

const READ_WITH_RUNTIME_INDEX: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    متغير ص = مصفوفة_ثنائية_صفوف(م) - 1
    اطبع(مصفوفة_ثنائية_احصل(م, ص, 0))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ROWS_AFTER_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    اطبع(مصفوفة_ثنائية_صفوف(م))
    أرجع 0
}
"#;

const STORE_AFTER_FREE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 7)
    أرجع 0
}
"#;

const REALLOCATE_THEN_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    م = مصفوفة_ثنائية_جديدة(2, 2)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

#[test]
fn b21_01_a_read_before_the_release_is_checked_and_accepted() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READ_THEN_FREE, "b21_01.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            compiled.output.status.success(),
            "b21_01 {route}: {}",
            compiled.text
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        let reason = element_reason(&compiled.text);
        assert_eq!(read_counts(&compiled.text), (1, 0), "{route}: {reason}");
        assert_eq!(
            count_in_reason(&reason, "indexed stores checked"),
            1,
            "{route}: a read earns no store credit: {reason}"
        );
        assert_eq!(count_in_reason(&reason, "evidence gap(s)"), 0, "{route}");
        assert_eq!(release_candidates(&compiled.text), 1, "{route}");
    }
    let (code, output) = run(READ_THEN_FREE, "b21_01_run.sha");
    assert_eq!(code, 0, "{output}");
    assert!(
        output.contains('4'),
        "the read must return the stored value: {output}"
    );
}

#[test]
fn b21_02_a_read_after_the_release_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READ_AFTER_FREE, "b21_02.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: reading after the release must be a use after free:\n{}",
            compiled.text
        );
        assert!(compiled.text.contains("OGA-UAM-USE"), "{route}");
        assert_eq!(release_candidates(&compiled.text), 1, "{route}");
        assert_eq!(read_counts(&compiled.text), (1, 0), "{route}");
    }
}

#[test]
fn b21_03_a_second_release_of_the_same_handle_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(DOUBLE_FREE, "b21_03.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}"
        );
        assert_eq!(
            release_candidates(&compiled.text),
            2,
            "{route}: both releases are candidates"
        );
        assert_eq!(
            after_element(&compiled.text, " violations="),
            1,
            "{route}: exactly the second one is a double release"
        );
    }
}

#[test]
fn b21_04_a_read_through_an_alias_after_the_release_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(ALIAS_READ_AFTER_FREE, "b21_04.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: the copy alias names the same anchor:\n{}",
            compiled.text
        );
        assert!(compiled.text.contains("OGA-UAM-USE"), "{route}");
        assert_eq!(read_counts(&compiled.text), (1, 0), "{route}");
    }
    // The correct order through the same alias stays accepted.
    let ordered = ALIAS_READ_AFTER_FREE.replace(
        "    مصفوفة_ثنائية_حرر(م)\n    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))\n",
        "    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))\n    مصفوفة_ثنائية_حرر(م)\n",
    );
    for arena in [false, true] {
        let (_dir, compiled) = compile(&ordered, "b21_04_ordered.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: {}",
            compiled.text
        );
    }
}

#[test]
fn b21_05_a_read_row_outside_the_declared_rows_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READ_ROW_OUT_OF_BOUNDS, "b21_05.sha", arena);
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
            compiled.text.contains("2D element read")
                && compiled.text.contains("row index 2")
                && compiled.text.contains("2x3"),
            "{route}: the diagnostic must name the read, the axis, the index and the shape:\n{}",
            compiled.text
        );
        assert_eq!(read_counts(&compiled.text), (1, 1), "{route}");
        assert_eq!(
            count_in_reason(&element_reason(&compiled.text), "out-of-bounds access(es)"),
            1,
            "{route}"
        );
    }
}

#[test]
fn b21_06_a_read_column_outside_the_declared_columns_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READ_COLUMN_OUT_OF_BOUNDS, "b21_06.sha", arena);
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
        assert_eq!(read_counts(&compiled.text), (1, 1), "{route}");
    }
}

#[test]
fn b21_07_a_runtime_read_index_makes_no_claim() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(READ_WITH_RUNTIME_INDEX, "b21_07.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}"
        );
        assert_eq!(
            read_counts(&compiled.text),
            (1, 0),
            "{route}: a checked read with no static bound: {}",
            element_reason(&compiled.text)
        );
    }
    let (code, output) = run(READ_WITH_RUNTIME_INDEX, "b21_07_run.sha");
    assert_eq!(code, 0, "{output}");
}

#[test]
fn b21_08_a_dimension_query_after_the_release_is_rejected() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(ROWS_AFTER_FREE, "b21_08.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: the dimensions live in the released header:\n{}",
            compiled.text
        );
        assert!(compiled.text.contains("OGA-UAM-USE"), "{route}");
        // The clause stays absent: this program has no 2D read.
        assert_eq!(read_counts(&compiled.text), (-1, -1), "{route}");
    }
}

#[test]
fn b21_09_a_store_after_the_release_is_rejected() {
    // Supersedes `b20_07` (addendum A1): the same program used to be pinned at
    // Accept because the release obligations were stated over the 1D symbol only.
    for arena in [false, true] {
        let (_dir, compiled) = compile(STORE_AFTER_FREE, "b21_09.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}"
        );
        assert!(compiled.text.contains("OGA-UAM-USE"), "{route}");
    }
}

#[test]
fn b21_10_reallocating_the_local_starts_a_fresh_anchor() {
    for arena in [false, true] {
        let (_dir, compiled) = compile(REALLOCATE_THEN_READ, "b21_10.sha", arena);
        let route = if arena { "arena" } else { "legacy" };
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: re-initialising the released local ends the walk:\n{}",
            compiled.text
        );
        assert_eq!(release_candidates(&compiled.text), 2, "{route}");
        assert_eq!(read_counts(&compiled.text), (1, 0), "{route}");
    }
    let (code, output) = run(REALLOCATE_THEN_READ, "b21_10_run.sha");
    assert_eq!(code, 0, "{output}");
}
