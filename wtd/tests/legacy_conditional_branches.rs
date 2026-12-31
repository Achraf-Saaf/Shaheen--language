//! Legacy route must lower the normalized ConditionalExpression branches that
//! the normalizer produces from `اذا دع`, `طابق`, and `اختر`.
//! These branches are reachable on the default (non-arena) route.

use std::fs;
use std::process::Command;

fn compile_and_run(source: &str, name: &str, arena: bool) -> String {
    let dir = tempfile::tempdir().expect("conditional temp dir");
    let source_path = dir.path().join(name);
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        cmd.arg("--arena");
    }
    let output = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let route = if arena { "arena" } else { "legacy" };
    assert_eq!(
        output.status.code(),
        Some(0),
        "{name} {route} compile failed:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "{name} {route} must be accepted by the gate:\n{text}"
    );
    let artifact = dir.path().join("output.exe");
    assert!(
        artifact.exists(),
        "{name} {route} artifact missing:\n{text}"
    );
    let run = Command::new(&artifact)
        .current_dir(dir.path())
        .output()
        .expect("run artifact");
    assert_eq!(
        run.status.code(),
        Some(0),
        "{name} {route} execution failed"
    );
    String::from_utf8_lossy(&run.stdout)
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(",")
}

const IFLET: &str = r#"
دالة رئيسية() -> عدد {
    متغير خ = بعض(10)
    اذا دع س = خ {
        اطبع(س)
    } والا {
        اطبع(0)
    }
    أرجع 0
}
"#;

const MATCH: &str = r#"
دالة رئيسية() -> عدد {
    طابق بعض(42) {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    أرجع 0
}
"#;

const SWITCH: &str = r#"
دالة رئيسية() -> عدد {
    متغير س = 2
    اختر (س) {
        حالة 1 { اطبع(1) }
        حالة 2 { اطبع(2) }
        افتراضي { اطبع(0) }
    }
    أرجع 0
}
"#;

#[test]
fn normalized_iflet_branch_runs_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(IFLET, "iflet.sha", arena), "10");
    }
}

#[test]
fn normalized_match_pattern_branch_runs_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(MATCH, "match.sha", arena), "42");
    }
}

#[test]
fn normalized_switch_value_branch_runs_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(SWITCH, "switch.sha", arena), "2");
    }
}

const IFLET_FACT: &str = r#"
دالة رئيسية() -> عدد {
    متغير خ: خيار<نص> = بعض("مرحبا")
    اذا دع س = خ {
        متغير ت = س
        اطبع(ت)
    } والا {
        اطبع("لا")
    }
    أرجع 0
}
"#;

const MATCH_FACT: &str = r#"
دالة رئيسية() -> عدد {
    متغير خ: خيار<نص> = بعض("مرحبا")
    طابق خ {
        بعض(ص) => { متغير ت = ص; اطبع(ت) }
        لا_شيء => { اطبع("لا") }
    }
    أرجع 0
}
"#;

const SWITCH_FACT: &str = r#"
دالة رئيسية() -> عدد {
    متغير س = 2
    متغير م = [1, 2, 3]
    اختر (س) {
        حالة 1 { متغير ت = م; اطبع(مصفوفة_طول(ت)) }
        حالة 2 { متغير ت = م; اطبع(مصفوفة_طول(ت)) }
        افتراضي { اطبع(0) }
    }
    أرجع 0
}
"#;

const MATCH_ARM_TAIL_FACT: &str = r#"
دالة اصنع(س: عدد) -> نص {
    طابق س {
        1 => { متغير م = "مرحبا"; م }
        _ => { "لا" }
    }
}
دالة رئيسية() -> عدد {
    متغير ن = اصنع(1)
    اطبع(ن)
    أرجع 0
}
"#;

#[test]
fn normalized_iflet_fact_traversal_binds_payload_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(IFLET_FACT, "iflet_fact.sha", arena), "مرحبا");
    }
}

#[test]
fn normalized_match_fact_traversal_binds_pattern_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(MATCH_FACT, "match_fact.sha", arena), "مرحبا");
    }
}

#[test]
fn normalized_switch_fact_traversal_moves_in_arm_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(SWITCH_FACT, "switch_fact.sha", arena), "3");
    }
}

#[test]
fn normalized_match_arm_tail_move_fact_on_legacy_route() {
    assert_eq!(
        compile_and_run(MATCH_ARM_TAIL_FACT, "match_tail_fact.sha", false),
        "مرحبا"
    );
}

const CONDITION: &str = r#"
دالة رئيسية() -> عدد {
    متغير س = 5
    اذا س > 3 {
        اطبع(1)
    } والا {
        اطبع(0)
    }
    أرجع 0
}
"#;

const DEFAULT_ONLY: &str = r#"
دالة رئيسية() -> عدد {
    متغير س = 9
    اختر (س) {
        حالة 1 { اطبع(1) }
        حالة 2 { اطبع(2) }
        افتراضي { اطبع(0) }
    }
    أرجع 0
}
"#;

#[test]
fn normalized_condition_branch_runs_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(CONDITION, "condition.sha", arena), "1");
    }
}

#[test]
fn normalized_default_branch_runs_on_both_routes() {
    for arena in [false, true] {
        assert_eq!(compile_and_run(DEFAULT_ONLY, "default.sha", arena), "0");
    }
}

const IFLET_STRING: &str = r#"
دالة رئيسية() -> عدد {
    متغير خ: خيار<نص> = بعض("abc")
    اذا دع س = خ {
        اطبع(س)
    } والا {
        اطبع("def")
    }
    أرجع 0
}
"#;

const SWITCH_STRING: &str = r#"
دالة اصنع(س: عدد) -> نص {
    اختر (س) {
        حالة 1 { "one" }
        حالة 2 { "two" }
        افتراضي { "zero" }
    }
}
دالة رئيسية() -> عدد {
    متغير ن = اصنع(2)
    اطبع(ن)
    أرجع 0
}
"#;

#[test]
fn normalized_iflet_string_branch_runs_on_legacy_route() {
    assert_eq!(
        compile_and_run(IFLET_STRING, "iflet_string.sha", false),
        "abc"
    );
}

#[test]
fn normalized_switch_string_branch_runs_on_legacy_route() {
    assert_eq!(
        compile_and_run(SWITCH_STRING, "switch_string.sha", false),
        "two"
    );
}

const IFLET_STRUCT: &str = r#"
هيكل نقطة { قيم: عدد }

دالة رئيسية() -> عدد {
    متغير خ: خيار<نقطة> = بعض(نقطة { قيم: 42 })
    اذا دع س = خ {
        اطبع(س.قيم)
    } والا {
        اطبع(0)
    }
    أرجع 0
}
"#;

const SWITCH_STRUCT: &str = r#"
هيكل نقطة { قيم: عدد }

دالة رئيسية() -> عدد {
    متغير س = 2
    اختر (س) {
        حالة 1 { اطبع(1); نقطة { قيم: 1 } }
        حالة 2 { اطبع(2); نقطة { قيم: 2 } }
        افتراضي { اطبع(0); نقطة { قيم: 0 } }
    }
    أرجع 0
}
"#;

#[test]
fn normalized_iflet_struct_branch_runs_on_legacy_route() {
    assert_eq!(compile_and_run(IFLET_STRUCT, "iflet_struct.sha", false), "42");
}

#[test]
fn normalized_switch_struct_branch_runs_on_legacy_route() {
    assert_eq!(compile_and_run(SWITCH_STRUCT, "switch_struct.sha", false), "2");
}
