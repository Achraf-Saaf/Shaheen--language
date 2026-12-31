//! B21 (#68/#21) — focused controls for the 2D handle's lifetime and reads.
//!
//! Frozen basis: `PREREGISTRATION_B21.md` (`90223369…`) and its addendum
//! (`PREREGISTRATION_B21_ADDENDUM.md`, `4804c9bf…`), both written before this
//! file. Every control runs on **both** front ends; the two must agree.
//!
//! What the slice proves: the raw 2D handle names one allocation anchor. Either
//! the 2D-specific or generic pointer release retires it (and every copy alias);
//! later reads, stores and dimension queries are use after free. The reader is
//! bounded by the declared shape without earning store credit.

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

const REALLOCATE_2D_THEN_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ن = ذاكرة_إعادة(م, 48)
    مصفوفة_ثنائية_عيّن(ن, 1, 1, 29)
    اطبع(مصفوفة_ثنائية_احصل(ن, 1, 1))
    مصفوفة_ثنائية_حرر(ن)
    أرجع 0
}
"#;

const READ_2D_ALIAS_AFTER_REALLOC: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ن = م
    م = ذاكرة_إعادة(م, 48)
    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const RELEASE_2D_THROUGH_HELPER: &str = r#"دالة حرر_مصفوفة(م: مؤشر) {
    مصفوفة_ثنائية_حرر(م)
}

دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    حرر_مصفوفة(م)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    أرجع 0
}
"#;

const RETURN_2D_FROM_FACTORY: &str = r#"دالة اصنع_مصفوفة() -> مؤشر {
    أرجع مصفوفة_ثنائية_جديدة(2, 2)
}

دالة رئيسية() -> عدد {
    متغير م = اصنع_مصفوفة()
    مصفوفة_ثنائية_عيّن(م, 1, 1, 41)
    اطبع(مصفوفة_ثنائية_احصل(م, 1, 1))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const READ_FACTORY_RESULT_AFTER_FREE: &str = r#"دالة اصنع_مصفوفة() -> مؤشر {
    أرجع مصفوفة_ثنائية_جديدة(2, 2)
}

دالة رئيسية() -> عدد {
    متغير م = اصنع_مصفوفة()
    مصفوفة_ثنائية_حرر(م)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    أرجع 0
}
"#;

const CONDITIONAL_RELEASE_THEN_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    إذا (مصفوفة_ثنائية_صفوف(م) > 0) {
        مصفوفة_ثنائية_حرر(م)
    }
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    أرجع 0
}
"#;

const LOOP_RELEASE_THEN_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ع = 0
    طالما (ع < 1) {
        مصفوفة_ثنائية_حرر(م)
        ع = ع + 1
    }
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    أرجع 0
}
"#;

const STRUCT_FIELD_2D_HANDLE: &str = r#"هيكل صندوق { ع: مؤشر }

دالة رئيسية() -> عدد {
    متغير س: صندوق
    س.ع = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_عيّن(س.ع, 1, 1, 37)
    اطبع(مصفوفة_ثنائية_احصل(س.ع, 1, 1))
    مصفوفة_ثنائية_حرر(س.ع)
    أرجع 0
}
"#;

const STRUCT_FIELD_ALIAS_AFTER_2D_RELEASE: &str = r#"هيكل صندوق { ع: مؤشر }

دالة رئيسية() -> عدد {
    متغير س: صندوق
    س.ع = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ن: مؤشر = س.ع
    مصفوفة_ثنائية_حرر(س.ع)
    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))
    أرجع 0
}
"#;

const PASS_2D_HANDLE_TO_UNKNOWN_EXTERN: &str = r#"خارجي "opaque_hold" دالة احتفظ(م: مؤشر)

دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    غير_آمن {
        احتفظ(م)
    }
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ARRAY_ELEMENT_2D_HANDLE: &str = r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<مؤشر>
خارجي دالة مصفوفة_عين(م: &مصفوفة<مؤشر>, مؤشر: عدد, قيمة: مؤشر)
خارجي دالة مصفوفة_احصل(م: &مصفوفة<مؤشر>, مؤشر: عدد) -> مؤشر

دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير حاويات: مصفوفة<مؤشر>
    متغير مسترجع: مؤشر
    غير_آمن {
        حاويات = مصفوفة_جديدة(1)
        مصفوفة_عين(حاويات, 0, م)
        مسترجع = مصفوفة_احصل(حاويات, 0)
    }
    مصفوفة_ثنائية_عيّن(مسترجع, 1, 1, 55)
    اطبع(مصفوفة_ثنائية_احصل(مسترجع, 1, 1))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ARRAY_HANDLE_RELEASE_THEN_READ: &str = r#"خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<مؤشر>
خارجي دالة مصفوفة_عين(م: &مصفوفة<مؤشر>, مؤشر: عدد, قيمة: مؤشر)
خارجي دالة مصفوفة_احصل(م: &مصفوفة<مؤشر>, مؤشر: عدد) -> مؤشر

دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير حاويات: مصفوفة<مؤشر>
    متغير مسترجع: مؤشر
    غير_آمن {
        حاويات = مصفوفة_جديدة(1)
        مصفوفة_عين(حاويات, 0, م)
        مسترجع = مصفوفة_احصل(حاويات, 0)
    }
    مصفوفة_ثنائية_حرر(م)
    اطبع(مصفوفة_ثنائية_احصل(مسترجع, 0, 0))
    أرجع 0
}
"#;

const GENERIC_RELEASE_THEN_READ: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    متغير ن = م
    حرر_ذاكرة(م)
    اطبع(مصفوفة_ثنائية_احصل(ن, 0, 0))
    أرجع 0
}
"#;

const GENERIC_RELEASE_THEN_WRITE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    حرر_ذاكرة(م)
    مصفوفة_ثنائية_عيّن(م, 0, 0, 7)
    أرجع 0
}
"#;

const GENERIC_RELEASE_THEN_ROWS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    حرر_ذاكرة(م)
    اطبع(مصفوفة_ثنائية_صفوف(م))
    أرجع 0
}
"#;

const GENERIC_RELEASE_THEN_COLS: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    حرر_ذاكرة(م)
    اطبع(مصفوفة_ثنائية_أعمدة(م))
    أرجع 0
}
"#;

const GENERIC_RELEASE_THEN_ARRAY_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    حرر_ذاكرة(م)
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const ARRAY_RELEASE_THEN_GENERIC_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    حرر_ذاكرة(م)
    أرجع 0
}
"#;

const INVALID_2D_HANDLE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مؤشر_من(1)
    اطبع(مصفوفة_ثنائية_احصل(م, 0, 0))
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

#[test]
fn b21_14_realloc_keeps_the_2d_handle_valid_only_at_its_result() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(REALLOCATE_2D_THEN_READ, "b21_14_valid.sha", arena);
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: the reallocated 2D result should remain usable:\n{}",
            compiled.text
        );
        let (code, output) = run_with_route(REALLOCATE_2D_THEN_READ, "b21_14_run.sha", arena);
        assert_eq!(code, 0, "{route}: {output}");

        let (_dir, stale) = compile(READ_2D_ALIAS_AFTER_REALLOC, "b21_14_stale.sha", arena);
        assert!(
            verdict(&stale.text).contains("verdict=Reject"),
            "{route}: an alias to the pre-realloc handle must be rejected:\n{}",
            stale.text
        );
        assert!(
            stale.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: stale handle rejection must identify use-after-release:\n{}",
            stale.text
        );
    }
}

#[test]
fn b21_15_release_through_a_user_function_invalidates_the_2d_handle() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(
            RELEASE_2D_THROUGH_HELPER,
            "b21_15_helper_release.sha",
            arena,
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: helper release must invalidate the caller's handle:\n{}",
            compiled.text
        );
        assert!(
            compiled.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: use-after-release must be reported:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b21_16_factory_return_preserves_the_2d_allocation_token() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(RETURN_2D_FROM_FACTORY, "b21_16_factory.sha", arena);
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: caller must receive the factory's 2D allocation token:\n{}",
            compiled.text
        );
        let (code, output) = run_with_route(RETURN_2D_FROM_FACTORY, "b21_16_run.sha", arena);
        assert_eq!(code, 0, "{route}: {output}");

        let (_dir, released) =
            compile(READ_FACTORY_RESULT_AFTER_FREE, "b21_16_released.sha", arena);
        assert!(
            verdict(&released.text).contains("verdict=Reject"),
            "{route}: factory result must remain tracked after returning:\n{}",
            released.text
        );
        assert!(
            released.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: a released factory result must reject later access:\n{}",
            released.text
        );
    }
}

#[test]
fn b21_17_conditional_release_is_not_hidden_at_the_control_flow_join() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(
            CONDITIONAL_RELEASE_THEN_READ,
            "b21_17_conditional_release.sha",
            arena,
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: a possible release before read must be rejected:\n{}",
            compiled.text
        );
        assert!(
            compiled.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: control-flow join must preserve released possibility:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b21_18_loop_release_is_not_hidden_at_the_loop_exit() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(LOOP_RELEASE_THEN_READ, "b21_18_loop_release.sha", arena);
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: a loop release must invalidate the post-loop handle:\n{}",
            compiled.text
        );
        assert!(
            compiled.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: loop fixpoint must retain the released possibility:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b21_19_struct_field_aliases_preserve_2d_lifetime_tracking() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(STRUCT_FIELD_2D_HANDLE, "b21_19_field.sha", arena);
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: a live 2D handle in a struct field must be usable:\n{}",
            compiled.text
        );
        let (code, output) = run_with_route(STRUCT_FIELD_2D_HANDLE, "b21_19_run.sha", arena);
        assert_eq!(code, 0, "{route}: {output}");

        let (_dir, released) = compile(
            STRUCT_FIELD_ALIAS_AFTER_2D_RELEASE,
            "b21_19_alias.sha",
            arena,
        );
        assert!(
            verdict(&released.text).contains("verdict=Reject"),
            "{route}: field and local aliases must share release state:\n{}",
            released.text
        );
        assert!(
            released.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: later access through the alias must be diagnosed:\n{}",
            released.text
        );
    }
}

#[test]
fn b21_20_unknown_extern_pointer_effect_is_reported_as_unverified_coverage() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(
            PASS_2D_HANDLE_TO_UNKNOWN_EXTERN,
            "b21_20_unknown_extern.sha",
            arena,
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: the current gate accepts the unsafe extern boundary:\n{}",
            compiled.text
        );
        assert!(
            compiled.text.contains("unknown-callee"),
            "{route}: passing a tracked 2D handle to an unsummarized extern must remain visible as an evidence gap:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b21_21_pointer_array_preserves_2d_handle_on_both_routes() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(ARRAY_ELEMENT_2D_HANDLE, "b21_21_pointer_array.sha", arena);
        assert!(
            verdict(&compiled.text).contains("verdict=Accept"),
            "{route}: explicit pointer element type must authorize typed array access:\n{}",
            compiled.text
        );
        let (code, output) = run_with_route(ARRAY_ELEMENT_2D_HANDLE, "b21_21_run.sha", arena);
        assert_eq!(code, 0, "{route}: {output}");
    }
}

#[test]
fn b21_22_array_retrieved_handle_is_rejected_after_release() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (_dir, compiled) = compile(
            ARRAY_HANDLE_RELEASE_THEN_READ,
            "b21_22_array_alias_release.sha",
            arena,
        );
        assert!(
            verdict(&compiled.text).contains("verdict=Reject"),
            "{route}: a handle read from a pointer array must not survive its release:\n{}",
            compiled.text
        );
        assert!(
            compiled.text.contains("DBLFREE-RELEASE-U1"),
            "{route}: the array-retrieved alias must be diagnosed as use-after-release:\n{}",
            compiled.text
        );
    }
}

#[test]
fn b21_11_generic_pointer_release_also_invalidates_a_2d_handle() {
    // The 2D allocation is a raw malloc-backed pointer; the general memory
    // release API can free it too, so subsequent reads, writes and dimension
    // queries through either copy must be rejected.
    for (name, source) in [
        ("b21_11_read.sha", GENERIC_RELEASE_THEN_READ),
        ("b21_11_write.sha", GENERIC_RELEASE_THEN_WRITE),
        ("b21_11_rows.sha", GENERIC_RELEASE_THEN_ROWS),
        ("b21_11_cols.sha", GENERIC_RELEASE_THEN_COLS),
    ] {
        for arena in [false, true] {
            let route = if arena { "arena" } else { "legacy" };
            let (_dir, compiled) = compile(source, name, arena);
            assert!(
                verdict(&compiled.text).contains("verdict=Reject"),
                "{name} {route}: generic pointer release must invalidate the 2D handle:\n{}",
                compiled.text
            );
            assert!(
                compiled.text.contains("DBLFREE-RELEASE-U1"),
                "{name} {route}: {}",
                compiled.text
            );
        }
    }
}

#[test]
fn b21_12_generic_and_2d_releases_share_one_allocation_identity() {
    for (name, source) in [
        (
            "b21_12_generic_first.sha",
            GENERIC_RELEASE_THEN_ARRAY_RELEASE,
        ),
        ("b21_12_array_first.sha", ARRAY_RELEASE_THEN_GENERIC_RELEASE),
    ] {
        for arena in [false, true] {
            let route = if arena { "arena" } else { "legacy" };
            let (_dir, compiled) = compile(source, name, arena);
            assert!(
                verdict(&compiled.text).contains("verdict=Reject"),
                "{name} {route}: cross-API double release must be rejected:\n{}",
                compiled.text
            );
            assert!(
                compiled.text.contains("DBLFREE-RELEASE-R1"),
                "{name} {route}: the release axis must identify the duplicate:\n{}",
                compiled.text
            );
        }
    }
}

#[test]
fn b21_13_runtime_rejects_a_non_2d_pointer_before_reading_its_header() {
    for arena in [false, true] {
        let route = if arena { "arena" } else { "legacy" };
        let (code, output) = run_with_route(INVALID_2D_HANDLE, "b21_13.sha", arena);
        assert_ne!(code, 0, "{route}: invalid handles must not succeed");
        assert!(
            output.contains("invalid or released 2D array handle"),
            "{route}: runtime must reject the handle before dereferencing it:\n{output}"
        );
    }
}
