//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APPEND: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أضف(م, 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const REPEATED: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أضف(م, 30)
    مصفوفة_أضف(م, 40)
    اطبع(م[1])
    اطبع(م[2])
    اطبع(م[3])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const LOCAL: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ق = 30
    مصفوفة_أضف(م, ق)
    اطبع(م[1])
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const FOLDED: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفه_اضف(م, 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const INSERT_AT_LENGTH: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أدرج(م, مصفوفة_طول(م), 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أزل(م, 0)
    اطبع(م[0])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const DISCARDED_BLOCK: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    {
        مصفوفة_أضف(م, 30)
    }
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const DISCARDED_IF_BLOCK: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    إذا صحيح {
        مصفوفة_أضف(م, 30)
    }
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const USED_BINDING: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ن = مصفوفة_أضف(م, 30)
    اطبع(ن[2])
    اطبع(مصفوفة_طول(ن))
    أرجع 0
}
"#;

const UNUSED_BINDING: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ن = مصفوفة_أضف(م, 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const ASSIGNED: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ن: مصفوفة<عدد> = [0]
    ن = مصفوفة_أضف(م, 30)
    اطبع(م[2])
    أرجع 0
}
"#;

const RETURNED: &str = r#"دالة أضف(م: مصفوفة<عدد>) -> مصفوفة<عدد> {
    أرجع مصفوفة_أضف(م, 30)
}

دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ن = أضف(م)
    اطبع(ن[2])
    أرجع 0
}
"#;

const NESTED_ARGUMENT: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    اطبع(مصفوفة_طول(مصفوفة_أضف(م, 30)))
    اطبع(م[2])
    أرجع 0
}
"#;

const BORROWED_ARGUMENT: &str = r#"خارجي دالة اقرأ_الطول(م: &مصفوفة<عدد>) -> عدد

دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    اطبع(اقرأ_الطول(&مصفوفة_أضف(م, 30)))
    أرجع 0
}
"#;

const SELF_ASSIGNED: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    م = مصفوفة_أضف(م, 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

struct Compilation {
    dir: tempfile::TempDir,
    code: i32,
    text: String,
    ir: String,
}

impl Compilation {
    fn artifact(&self) -> PathBuf {
        self.dir.path().join("output.exe")
    }
}

fn route(arena: bool) -> &'static str {
    if arena {
        "arena"
    } else {
        "legacy"
    }
}

fn compile(source: &str, name: &str, arena: bool, stop_at_ir: bool) -> Compilation {
    compile_inner(source, name, arena, stop_at_ir, false)
}

fn compile_inner(
    source: &str,
    name: &str,
    arena: bool,
    stop_at_ir: bool,
    force: bool,
) -> Compilation {
    let dir = tempfile::tempdir().expect("B25A workspace");
    let source_path = dir.path().join(name);
    fs::write(&source_path, source).expect("write B25A source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source_path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        command.arg("--arena");
    }
    if stop_at_ir {
        command.args(["--stop-after", "ir"]);
    }
    if force {
        command.arg("--force");
    }
    let output = command.output().expect("run Shahin");
    Compilation::from_output(output, dir)
}

impl Compilation {
    fn from_output(output: Output, dir: tempfile::TempDir) -> Self {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let text = format!("{stdout}\n{stderr}");
        let ir =
            fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_else(|_| text.clone());
        Self {
            dir,
            code: output.status.code().unwrap_or(-99),
            text,
            ir,
        }
    }
}

fn assert_accept(compiled: &Compilation, arena: bool, control: &str) {
    assert_eq!(
        compiled.code,
        0,
        "{} {} compile: {}",
        control,
        route(arena),
        compiled.text
    );
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "{} {} accept: {}",
        control,
        route(arena),
        compiled.text
    );
    assert!(
        compiled.artifact().exists(),
        "{} {} artifact: {}",
        control,
        route(arena),
        compiled.text
    );
}

fn assert_program(compiled: &Compilation, arena: bool, control: &str, expected: &[&str]) {
    assert_accept(compiled, arena, control);
    let output = Command::new(compiled.artifact())
        .current_dir(compiled.dir.path())
        .output()
        .expect("run B25A artifact");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} {} execution: {}",
        control,
        route(arena),
        compiled.text
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(
        lines,
        expected,
        "{} {} stdout: {}",
        control,
        route(arena),
        stdout
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.is_empty(),
        "{} {} stderr: {}",
        control,
        route(arena),
        stderr
    );
}

fn free_calls(ir: &str) -> usize {
    ir.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("call void @shahin_array_free("))
        .count()
}

fn assert_runs(source: &str, name: &str, expected: &[&str], one_free: bool) {
    for arena in [false, true] {
        let compiled = compile(source, name, arena, false);
        assert_program(&compiled, arena, name, expected);
        if one_free {
            assert_eq!(
                free_calls(&compiled.ir),
                1,
                "{} {} frees:\n{}",
                name,
                route(arena),
                compiled.ir
            );
        }
    }
}

fn assert_rejected(compiled: &Compilation, arena: bool, control: &str, alias_error: bool) {
    assert_ne!(
        compiled.code,
        0,
        "{} {} rejection: {}",
        control,
        route(arena),
        compiled.text
    );
    if alias_error {
        assert!(
            compiled.text.contains("errorE40012"),
            "{} {} E40012: {}",
            control,
            route(arena),
            compiled.text
        );
    }
    assert!(
        !compiled.artifact().exists(),
        "{} {} artifact after rejection: {}",
        control,
        route(arena),
        compiled.text
    );
}

fn assert_alias_rejected(source: &str, name: &str) {
    for arena in [false, true] {
        let compiled = compile(source, name, arena, false);
        assert_rejected(&compiled, arena, name, true);
    }
}

#[test]
fn c1_single_literal_append() {
    assert_runs(APPEND, "c1.sha", &["30", "3"], false);
}

#[test]
fn c2_repeated_appends_have_one_release() {
    assert_runs(REPEATED, "c2.sha", &["20", "30", "40", "4"], true);
}

#[test]
fn c3_local_numeric_append() {
    assert_runs(LOCAL, "c3.sha", &["20", "30", "3"], false);
}

#[test]
fn c4_folded_spelling() {
    assert_runs(FOLDED, "c4.sha", &["30", "3"], false);
}

#[test]
fn c5_insert_at_length_regression() {
    assert_runs(INSERT_AT_LENGTH, "c5.sha", &["30", "3"], false);
}

#[test]
fn c6_numeric_remove_regression() {
    assert_runs(REMOVE, "c6.sha", &["20", "1"], false);
}

#[test]
fn c7_discarded_statement_has_one_release() {
    for arena in [false, true] {
        let compiled = compile(APPEND, "c7.sha", arena, true);
        assert_eq!(
            compiled.code,
            0,
            "c7 {} compile: {}",
            route(arena),
            compiled.text
        );
        assert!(
            compiled.text.contains("[GATE-REPORT] verdict=Accept"),
            "c7 {} accept: {}",
            route(arena),
            compiled.text
        );
        assert_eq!(
            free_calls(&compiled.ir),
            1,
            "c7 {} frees:\n{}",
            route(arena),
            compiled.ir
        );
        assert!(
            !compiled.artifact().exists(),
            "c7 {} must stop after IR",
            route(arena)
        );
    }
}

#[test]
fn c8_discarded_block_has_one_release() {
    assert_runs(DISCARDED_BLOCK, "c8.sha", &["30", "3"], true);
    assert_runs(DISCARDED_IF_BLOCK, "c8_if.sha", &["30", "3"], true);
}

#[test]
fn c9_used_direct_binding_is_rejected() {
    assert_alias_rejected(USED_BINDING, "c9.sha");
}

#[test]
fn c10_unused_direct_binding_is_rejected_even_with_force() {
    assert_alias_rejected(UNUSED_BINDING, "c10.sha");
    let compiled = compile_inner(UNUSED_BINDING, "c10_force.sha", true, false, true);
    assert_rejected(&compiled, true, "c10_force.sha", true);
}

#[test]
fn c11_assignment_and_direct_return_are_rejected() {
    assert_alias_rejected(ASSIGNED, "c11_assigned.sha");
    assert_alias_rejected(RETURNED, "c11_returned.sha");
}

#[test]
fn c12_nested_argument_and_direct_borrow_are_rejected() {
    assert_alias_rejected(NESTED_ARGUMENT, "c12_nested.sha");
    for arena in [false, true] {
        let compiled = compile(BORROWED_ARGUMENT, "c12_borrowed.sha", arena, false);
        assert_rejected(&compiled, arena, "c12_borrowed.sha", false);
    }
}

#[test]
fn c13_source_self_assignment_is_rejected() {
    assert_alias_rejected(SELF_ASSIGNED, "c13.sha");
}
