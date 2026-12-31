//! B24 controls for public numeric shifted array mutators.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use shahin::ownership::ParamOwnership;
use shahin::runtime_abi::{create_default_registry, LlvmType, RuntimeAbiSection};

const REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20, 30]
    مصفوفة_أزل(م, 1)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const INSERT: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 30]
    مصفوفة_أدرج(م, 1, 20)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const APPEND: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أدرج(م, مصفوفة_طول(م), 30)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const ARRAY_ALGORITHMS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [3, 1, 2]
    مصفوفة_عكس(م)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    مصفوفة_دور(م)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    مصفوفة_رتب(م, 0)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    مصفوفة_رتب(م, 1)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    أرجع 0
}
"#;

const ARRAY_GROW: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [7, 14]
    مصفوفة_كبر(م, 4)
    اطبع(مصفوفة_طول(م))
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    مصفوفة_عين(م, 3, 28)
    اطبع(م[3])
    أرجع 0
}
"#;

const ARRAY_SEARCH: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [7, 14, 21]
    اطبع(مصفوفة_ابحث(م, 14))
    اطبع(مصفوفة_ابحث(م, 9))
    أرجع 0
}
"#;

const STRING_SEARCH: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ", "ب"]
    مصفوفة_ابحث(م, "أ")
    أرجع 0
}
"#;

const STRING_SORT: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["ب", "أ"]
    مصفوفة_رتب(م, 0)
    أرجع 0
}
"#;

const STRING_REORDER: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["ج", "أ", "ب"]
    مصفوفة_عكس(م)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    مصفوفة_دور(م)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(م[2])
    أرجع 0
}
"#;

const FOLDED_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفه_ازل(م, 0)
    اطبع(م[0])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const NEGATIVE_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أزل(م, -1)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const HIGH_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أزل(م, 2)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const HIGH_INSERT: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أدرج(م, 9, 30)
    اطبع(م[0])
    اطبع(م[1])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#;

const STRING_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ", "ج"]
    مصفوفة_أزل(م, 0)
    أرجع 0
}
"#;

const STRING_INSERT: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ"]
    مصفوفة_أدرج(م, 1, "ج")
    أرجع 0
}
"#;

const NESTED_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<عدد>> = [[10], [20]]
    مصفوفة_أزل(م, 0)
    أرجع 0
}
"#;

const REFERENCE_REMOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    مصفوفة_أزل(&م, 0)
    أرجع 0
}
"#;

const UNKNOWN_REMOVE: &str = r#"دالة إزالة(م: مصفوفة) {
    مصفوفة_أزل(م, 0)
}

دالة رئيسية() -> عدد {
    أرجع 0
}
"#;

const GENERIC_REMOVE: &str = r#"دالة إزالة<ت>(م: مصفوفة<ت>) {
    مصفوفة_أزل(م, 0)
}

دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    إزالة(م)
    أرجع 0
}
"#;

const ABI_PROGRAM: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20, 30]
    مصفوفة_كبر(م, 4)
    مصفوفة_أزل(م, 1)
    متغير ن: مصفوفة<عدد> = [10, 30]
    مصفوفة_أدرج(ن, 1, 20)
    متغير موضع = مصفوفة_ابحث(ن, 20)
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
    let dir = tempfile::tempdir().expect("B24 workspace");
    let source_path = dir.path().join(name);
    fs::write(&source_path, source).expect("write B24 source");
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
    let output = command.output().expect("run Shahin");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let text = format!("{stdout}\n{stderr}");
    let ir = fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_else(|_| text.clone());
    Compilation {
        dir,
        code: output.status.code().unwrap_or(-99),
        text,
        ir,
    }
}

fn assert_accept(compiled: &Compilation, arena: bool, control: &str) {
    assert_eq!(
        compiled.code,
        0,
        "{} {} must compile: {}",
        control,
        route(arena),
        compiled.text
    );
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "{} {} must be accepted: {}",
        control,
        route(arena),
        compiled.text
    );
    assert!(compiled.artifact().exists(), "{}", compiled.text);
}

fn assert_program(
    compiled: &Compilation,
    arena: bool,
    control: &str,
    expected_stdout: &[&str],
    expected_stderr: Option<&str>,
) {
    assert_accept(compiled, arena, control);
    let output = Command::new(compiled.artifact())
        .current_dir(compiled.dir.path())
        .output()
        .expect("run B24 artifact");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} {} execution failed: {}",
        control,
        route(arena),
        compiled.text
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(
        lines,
        expected_stdout,
        "{} {} stdout mismatch: {}",
        control,
        route(arena),
        stdout
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(marker) = expected_stderr {
        assert!(
            stderr.contains(marker),
            "{} {} must report '{}': {}",
            control,
            route(arena),
            marker,
            stderr
        );
    } else {
        assert!(
            stderr.is_empty(),
            "{} {} unexpected stderr: {}",
            control,
            route(arena),
            stderr
        );
    }
}

fn assert_runs(source: &str, name: &str, expected: &[&str], stderr: Option<&str>) {
    for arena in [false, true] {
        let compiled = compile(source, name, arena, false);
        assert_program(&compiled, arena, name, expected, stderr);
    }
}

fn assert_rejected(source: &str, name: &str) {
    for arena in [false, true] {
        let compiled = compile(source, name, arena, false);
        assert_ne!(
            compiled.code,
            0,
            "{} {} must be rejected: {}",
            name,
            route(arena),
            compiled.text
        );
        assert!(
            compiled.text.contains("تتطلب مصفوفة<عدد>"),
            "{} {} must name the numeric-array contract: {}",
            name,
            route(arena),
            compiled.text
        );
        assert!(
            !compiled.artifact().exists(),
            "{} {} must not create an artifact: {}",
            name,
            route(arena),
            compiled.text
        );
    }
}

fn assert_call(ir: &str, return_type: &str, symbol: &str, expected_args: usize) {
    let prefix = format!("call {return_type} @{symbol}(");
    let line = ir
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("missing {prefix} in IR:\n{ir}"));
    let arguments = line
        .split_once('(')
        .and_then(|(_, rest)| rest.rsplit_once(')'))
        .map(|(args, _)| args)
        .expect("call arguments");
    let args: Vec<_> = arguments.split(',').map(str::trim).collect();
    assert_eq!(args.len(), expected_args, "wrong ABI arity: {line}");
    assert!(args[0].starts_with("i8*"), "container must be i8*: {line}");
    for arg in &args[1..] {
        assert!(
            arg.starts_with("i64"),
            "numeric argument must be i64: {line}"
        );
    }
}

#[test]
fn b24_01_numeric_remove_runs_on_both_routes() {
    assert_runs(REMOVE, "numeric_remove.sha", &["10", "30", "2"], None);
}

#[test]
fn b24_02_numeric_insert_runs_on_both_routes() {
    assert_runs(INSERT, "numeric_insert.sha", &["10", "20", "30", "3"], None);
}

#[test]
fn b24_03_insert_at_length_appends_on_both_routes() {
    assert_runs(APPEND, "numeric_append.sha", &["30", "3"], None);
}

#[test]
fn b24_04_folded_remove_reaches_the_same_runtime() {
    assert_runs(FOLDED_REMOVE, "folded_remove.sha", &["20", "1"], None);
}

#[test]
fn b24_05_negative_remove_reports_and_preserves_the_array() {
    assert_runs(
        NEGATIVE_REMOVE,
        "negative_remove.sha",
        &["10", "20", "2"],
        Some("مصفوفة_أزل index -1 out of bounds"),
    );
}

#[test]
fn b24_06_remove_at_length_reports_and_preserves_the_array() {
    assert_runs(
        HIGH_REMOVE,
        "high_remove.sha",
        &["10", "20", "2"],
        Some("مصفوفة_أزل index 2 out of bounds"),
    );
}

#[test]
fn b24_07_high_insert_reports_and_preserves_the_array() {
    assert_runs(
        HIGH_INSERT,
        "high_insert.sha",
        &["10", "20", "2"],
        Some("مصفوفة_أدرج index 9 out of bounds"),
    );
}

#[test]
fn b24_08_owned_nested_and_reference_arrays_are_rejected() {
    for (source, name) in [
        (STRING_REMOVE, "string_remove.sha"),
        (STRING_INSERT, "string_insert.sha"),
        (NESTED_REMOVE, "nested_remove.sha"),
        (REFERENCE_REMOVE, "reference_remove.sha"),
    ] {
        assert_rejected(source, name);
    }
}

#[test]
fn b24_09_unknown_and_unresolved_generic_arrays_are_rejected() {
    assert_rejected(UNKNOWN_REMOVE, "unknown_remove.sha");
    assert_rejected(GENERIC_REMOVE, "generic_remove.sha");
}

#[test]
fn b24_10_runtime_abi_and_llvm_calls_are_exact() {
    for (name, symbol, arity) in [
        ("مصفوفة_كبر", "shahin_array_grow", 2),
        ("مصفوفه_كبر", "shahin_array_grow", 2),
        ("مصفوفة_أزل", "shahin_array_remove_at", 2),
        ("مصفوفه_ازل", "shahin_array_remove_at", 2),
        ("مصفوفة_أدرج", "shahin_array_insert_at", 3),
        ("مصفوفه_ادرج", "shahin_array_insert_at", 3),
    ] {
        assert!(shahin::builtin_registry::is_builtin(name));
        assert_eq!(shahin::builtin_registry::param_count(name), Some(arity));
        assert_eq!(
            shahin::builtin_registry::builtin_return_type_name(name),
            "void"
        );
        assert_eq!(shahin::ast_to_mir::builtin_runtime_name(name), Some(symbol));
    }

    let registry = create_default_registry();
    assert!(registry.verify_all().is_empty());
    let grow = registry.get("shahin_array_grow").expect("grow ABI");
    assert_eq!(grow.llvm_decl, "declare void @shahin_array_grow(i8*, i64)");
    assert_eq!(grow.param_types, vec![LlvmType::Ptr, LlvmType::I64]);
    assert_eq!(grow.return_type, LlvmType::Void);
    assert_eq!(
        grow.param_ownership,
        vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]
    );
    assert!(grow.mutates_state);
    assert_eq!(grow.section, RuntimeAbiSection::Array);
    let remove = registry.get("shahin_array_remove_at").expect("remove ABI");
    assert_eq!(
        remove.llvm_decl,
        "declare void @shahin_array_remove_at(i8*, i64)"
    );
    assert_eq!(remove.param_types, vec![LlvmType::Ptr, LlvmType::I64]);
    assert_eq!(remove.return_type, LlvmType::Void);
    assert_eq!(
        remove.param_ownership,
        vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]
    );
    assert!(remove.mutates_state);
    assert_eq!(remove.section, RuntimeAbiSection::Array);

    let insert = registry.get("shahin_array_insert_at").expect("insert ABI");
    assert_eq!(
        insert.llvm_decl,
        "declare i64 @shahin_array_insert_at(i8*, i64, i64)"
    );
    assert_eq!(
        insert.param_types,
        vec![LlvmType::Ptr, LlvmType::I64, LlvmType::I64]
    );
    assert_eq!(insert.return_type, LlvmType::I64);
    assert_eq!(
        insert.param_ownership,
        vec![
            ParamOwnership::MutBorrow,
            ParamOwnership::Copy,
            ParamOwnership::Copy,
        ]
    );
    assert!(insert.mutates_state);
    assert_eq!(insert.section, RuntimeAbiSection::Array);

    for (name, symbol) in [
        ("مصفوفة_ابحث", "shahin_array_index_of"),
        ("مصفوفه_ابحث", "shahin_array_index_of"),
    ] {
        assert!(shahin::builtin_registry::is_builtin(name));
        assert_eq!(shahin::builtin_registry::param_count(name), Some(2));
        assert_eq!(
            shahin::builtin_registry::builtin_return_type_name(name),
            "number"
        );
        assert_eq!(shahin::ast_to_mir::builtin_runtime_name(name), Some(symbol));
    }
    let search = registry.get("shahin_array_index_of").expect("search ABI");
    assert_eq!(
        search.llvm_decl,
        "declare i64 @shahin_array_index_of(i8*, i64)"
    );
    assert_eq!(search.param_types, vec![LlvmType::Ptr, LlvmType::I64]);
    assert_eq!(search.return_type, LlvmType::I64);
    assert_eq!(
        search.param_ownership,
        vec![ParamOwnership::Borrow, ParamOwnership::Copy]
    );

    for arena in [false, true] {
        let compiled = compile(ABI_PROGRAM, "abi_program.sha", arena, true);
        assert_eq!(
            compiled.code,
            0,
            "{} ABI program must compile: {}",
            route(arena),
            compiled.text
        );
        assert!(!compiled.artifact().exists());
        assert!(compiled
            .ir
            .contains("declare void @shahin_array_remove_at(i8*, i64)"));
        assert!(compiled
            .ir
            .contains("declare void @shahin_array_grow(i8*, i64)"));
        assert!(compiled
            .ir
            .contains("declare i64 @shahin_array_insert_at(i8*, i64, i64)"));
        assert!(compiled
            .ir
            .contains("declare i64 @shahin_array_index_of(i8*, i64)"));
        assert_call(&compiled.ir, "void", "shahin_array_grow", 2);
        assert_call(&compiled.ir, "void", "shahin_array_remove_at", 2);
        assert_call(&compiled.ir, "void", "shahin_array_insert_at", 3);
        assert!(
            compiled.ir.contains("call i64 @shahin_array_index_of(i8*"),
            "{}",
            compiled.ir
        );
    }
}

#[test]
fn b24_11_array_growth_runs_on_both_routes() {
    assert_runs(
        ARRAY_GROW,
        "array_grow.sha",
        &["4", "7", "14", "0", "28"],
        None,
    );
}

#[test]
fn b24_12_array_algorithms_run_on_both_routes() {
    assert_runs(
        ARRAY_ALGORITHMS,
        "array_algorithms.sha",
        &["2", "1", "3", "1", "3", "2", "1", "2", "3", "3", "2", "1"],
        None,
    );
}

#[test]
fn b24_13_sort_rejects_non_numeric_arrays_on_both_routes() {
    assert_rejected(STRING_SORT, "string_sort.sha");
}

#[test]
fn b24_14_reverse_and_rotate_preserve_string_slots_on_both_routes() {
    assert_runs(
        STRING_REORDER,
        "string_reorder.sha",
        &["ب", "أ", "ج", "أ", "ج", "ب"],
        None,
    );
}

#[test]
fn b24_15_numeric_search_returns_index_or_minus_one_on_both_routes() {
    assert_runs(ARRAY_SEARCH, "array_search.sha", &["1", "-1"], None);
}

#[test]
fn b24_16_search_rejects_non_numeric_arrays_on_both_routes() {
    assert_rejected(STRING_SEARCH, "string_search.sha");
}
