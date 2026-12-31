//! #29-A — nested field path, Arena in-place binding slice.
//!
//! The defect: a struct literal bound to a name was materialised in a temporary
//! and copied into the binding, leaving two owners of the same owned leaves.
//! `اطبع(ن.اسم)` was therefore Reject on Arena (`DBLFREE-RELEASE-R1`) while
//! Legacy printed `أ` — and every nested path inherited the duplication.
//!
//! The slice under test:
//!   * a struct literal that initialises a binding is built in the binding's
//!     own slot (no temporary owner), and
//!   * a struct literal consumed by a struct-field host carries an anchored
//!     transfer fact, so the carrier moves it instead of aliasing it.
//!
//! Both routes must Accept, print the same value, and report zero
//! drop/dblfree/gap violations. 29-B (Legacy depth-3 missing drop) and 29-C
//! (nested field read into a binding) stay fail-closed and are NOT asserted
//! here as accepted.

use std::process::Command;

const NESTED: &str = "هيكل موقع { مدينة: نص, عمر: عدد }\n\
هيكل شخصيه { اسم: نص, موقع: موقع }\n\
دالة الرئيسية() {\n\
    متغير ن = شخصيه { اسم: \"أ\", موقع: موقع { مدينة: \"س\", عمر: 9 } };\n";

const ARRAY: &str = "هيكل موقع { مدينة: نص, عمر: عدد }\n\
هيكل شخصيه { اسم: نص, موقع: موقع }\n\
دالة الرئيسية() {\n\
    متغير م = [شخصيه { اسم: \"أ\", موقع: موقع { مدينة: \"س\", عمر: 9 } }];\n";

fn compile_and_run(source: &str, arena: bool) -> (String, Vec<String>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("input.sha");
    std::fs::write(&path, source).expect("write case");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.current_dir(dir.path())
        .arg(&path)
        .args(["--dump-gate-report"]);
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "arena={arena}: {text}");
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "arena={arena}: {text}"
    );
    for token in [
        "drop_violation=0",
        "dblfree_violation=0",
        "drop_gap=0",
        "false_copy=0",
    ] {
        assert!(
            text.split_whitespace().any(|t| t == token),
            "arena={arena}: missing {token}: {text}"
        );
    }
    let exe = dir.path().join("output.exe");
    assert!(exe.exists(), "arena={arena}: no executable: {text}");
    let run = Command::new(&exe)
        .current_dir(dir.path())
        .output()
        .expect("run exe");
    let stdout = String::from_utf8_lossy(&run.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    (text, stdout)
}

fn assert_dual_route(source: &str, expected: &[&str]) {
    for arena in [false, true] {
        let (_text, stdout) = compile_and_run(source, arena);
        let expected: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
        assert_eq!(stdout, expected, "arena={arena}");
    }
}

/// Smallest witness: a leaf field read off a named struct binding.
#[test]
fn leaf_field_read_binding_accepts_both_routes() {
    let source = format!("{NESTED}    اطبع(ن.اسم);\n}}\n");
    assert_dual_route(&source, &["أ"]);
}

/// Nested field read over a non-indexed binding.
#[test]
fn nested_field_read_binding_accepts_both_routes() {
    let source = format!("{NESTED}    اطبع(ن.موقع.مدينة);\n}}\n");
    assert_dual_route(&source, &["س"]);
}

/// Nested field read over an indexed element.
#[test]
fn nested_field_read_indexed_accepts_both_routes() {
    let source = format!("{ARRAY}    اطبع(م[0].موقع.مدينة);\n}}\n");
    assert_dual_route(&source, &["س"]);
}

/// Numeric leaf of a nested struct: no drop, same path.
#[test]
fn nested_numeric_leaf_accepts_both_routes() {
    let source = format!("{ARRAY}    اطبع_عدد(م[0].موقع.عمر);\n}}\n");
    assert_dual_route(&source, &["9"]);
}

/// Repeated nested reads do not consume the container.
#[test]
fn nested_field_read_repeated_accepts_both_routes() {
    let source = format!("{ARRAY}    اطبع(م[0].موقع.مدينة);\n    اطبع(م[0].موقع.مدينة);\n}}\n");
    assert_dual_route(&source, &["س", "س"]);
}

/// Depth-3 path: the array-element walk must reach the nested literals so
/// their transfer facts exist (29-B).
#[test]
fn deep_nested_field_read_accepts_both_routes() {
    let source = "هيكل مدينه { اسم: نص }\n\
هيكل موقع { مدينه: مدينه }\n\
هيكل شخصيه { موقع: موقع }\n\
دالة الرئيسية() {\n\
    متغير م = [شخصيه { موقع: موقع { مدينه: مدينه { اسم: \"د\" } } }];\n\
    اطبع(م[0].موقع.مدينه.اسم);\n\
}\n";
    assert_dual_route(source, &["د"]);
}

/// A struct-typed field read bound to a name (the shape #32's rule reaches).
#[test]
fn struct_field_bind_accepts_both_routes() {
    let source = format!("{ARRAY}    متغير ص = م[0].موقع;\n    اطبع(ص.مدينة);\n}}\n");
    assert_dual_route(&source, &["س"]);
}
