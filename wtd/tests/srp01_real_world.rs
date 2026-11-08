//! SRP-01: real-world SIS ownership regression cells.
//!
//! Positive gate cells stop after MIR and do not depend on LLVM/GCC. Seven
//! ignored cells exercise five local runtime paths and pin one known Arena
//! ownership rejection using the bundled Windows LLVM/w64devkit toolchain.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Mutex;

static RUNTIME_LOCK: Mutex<()> = Mutex::new(());

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn run_positive(file: &str) -> Output {
    let root = repo_root();
    let source = root.join("tests").join("srp01").join(file);
    Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&source)
        .args([
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ])
        .current_dir(&root)
        .output()
        .expect("run Shahin positive SRP-01 cell")
}

fn run_forced_negative(file: &str) -> Output {
    let root = repo_root();
    let source = root.join("tests").join("srp01").join(file);
    Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(["--dump-gate-report", "--force"])
        .arg(&source)
        .current_dir(&root)
        .output()
        .expect("run Shahin forced negative SRP-01 cell")
}

fn run_local_runtime(file: &str, extra_args: &[&str]) -> Output {
    let root = repo_root();
    let work = root.join("target").join("srp01_tmp");
    let llvm = root
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc")
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc");
    let w64 = root.join("w64devkit");

    fs::create_dir_all(&work).expect("create SRP-01 runtime directory");
    assert!(
        llvm.join("bin").is_dir(),
        "bundled LLVM bin directory is missing: {}",
        llvm.display()
    );
    assert!(
        w64.join("bin").is_dir(),
        "bundled w64devkit bin directory is missing: {}",
        w64.display()
    );

    let old_path = env::var_os("PATH").unwrap_or_default();
    let mut path_entries = vec![llvm.join("bin"), w64.join("bin")];
    path_entries.extend(env::split_paths(&old_path));
    let path = env::join_paths(path_entries).expect("compose runtime PATH");

    let source = root.join("tests").join("srp01").join(file);
    Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&source)
        .args(extra_args)
        .current_dir(&work)
        .env("SHAHIN_LLVM_PREFIX", &llvm)
        .env("SHAHIN_W64DEVKIT", &w64)
        .env("PATH", path)
        .env("TEMP", &work)
        .env("TMP", &work)
        .env("TMPDIR", &work)
        .output()
        .expect("run Shahin SRP-01 local runtime cell")
}

fn combined(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
fn stat_value(text: &str, key: &str) -> Option<usize> {
    let prefix = format!("{key}=");
    text.split_whitespace()
        .find_map(|token| token.strip_prefix(&prefix)?.parse().ok())
}

#[test]
fn sis_core_gate_has_real_move_drop_and_double_free_evidence() {
    let output = run_positive("sis_core.sha");
    let text = combined(&output);

    assert!(
        output.status.success(),
        "SIS core must pass through MIR and the ownership gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "SIS core must be accepted by the gate:\n{text}"
    );

    assert!(
        stat_value(&text, "dblfree_sites_checked").unwrap_or(0) >= 4,
        "release/access site coverage fell below four:\n{text}"
    );
    for evidence in [
        "uam_checked=2",
        "moves_classified=2",
        "drop_sites_checked=2",
        "dblfree_unanchored=0",
        "drop_violation=0",
        "dblfree_violation=0",
        "false_move=0",
        "false_copy=0",
    ] {
        assert!(
            text.contains(evidence),
            "SIS core is missing required evidence {evidence}:\n{text}"
        );
    }
}

#[test]
fn use_after_move_is_rejected_with_a_non_vacuous_witness() {
    let output = run_forced_negative("negative_use_after_move.sha");
    let text = combined(&output);

    assert!(
        !output.status.success(),
        "forced diagnostic-only UAM cell must remain non-successful:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Reject"),
        "use-after-move must be rejected by the ownership gate:\n{text}"
    );
    assert!(
        text.contains("OGA-UAM-USE"),
        "the gate must emit the use-after-move witness:\n{text}"
    );
    assert!(
        text.contains("uam_checked=1"),
        "the negative cell must prove one real Move was checked:\n{text}"
    );
}

#[test]
fn legal_move_reinitialization_is_accepted() {
    let output = run_positive("positive_move_reinit.sha");
    let text = combined(&output);

    assert!(
        output.status.success(),
        "legal move followed by reinitialization must pass:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "legal move/reinitialization must be accepted:\n{text}"
    );
    for evidence in [
        "uam_checked=1",
        "moves_classified=1",
        "false_copy=0",
        "drop_violation=0",
        "dblfree_violation=0",
    ] {
        assert!(
            text.contains(evidence),
            "move/reinitialization cell is missing {evidence}:\n{text}"
        );
    }
}

#[test]
fn array_and_loop_gate_accepts_with_anchored_drop_evidence() {
    let output = run_positive("collections_loop.sha");
    let text = combined(&output);

    assert!(
        output.status.success(),
        "array/loop cell must pass through MIR and the ownership gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "array/loop cell must be accepted:\n{text}"
    );
    for evidence in [
        "drop_sites_checked=1",
        "dblfree_unanchored=0",
        "drop_violation=0",
        "dblfree_violation=0",
    ] {
        assert!(
            text.contains(evidence),
            "array/loop cell is missing {evidence}:\n{text}"
        );
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn sis_core_full_runtime_executes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_runtime("sis_core.sha", &["--dump-gate-report"]);
    let text = combined(&output);

    assert!(
        output.status.success(),
        "SIS core full compile/link/run must succeed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.contains("dblfree_unanchored=0"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "21"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "7"), "{text}");
    assert!(
        text.lines().any(|line| line.trim() == "سليم"),
        "the moved user-name field must print from the compiled program:\n{text}"
    );
    assert!(
        text.lines().any(|line| line.trim() == "حاسوب"),
        "the moved product-name field must print from the compiled program:\n{text}"
    );
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn array_out_of_bounds_is_rejected_at_runtime() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_runtime("probes/array_oob_loop.sha", &[]);
    let text = combined(&output);

    assert!(
        !output.status.success(),
        "out-of-bounds array access must not complete successfully:\n{text}"
    );
    assert!(
        text.contains("array index out of bounds: 3 (length: 3)"),
        "runtime must report the precise invalid index and array length:\n{text}"
    );
}

fn prepare_module_work(name: &str) -> PathBuf {
    let root = repo_root();
    let source_dir = root.join("tests").join("srp01").join("modules");
    let work = root.join("target").join("srp01_tmp").join(name);
    fs::create_dir_all(&work).expect("create module work directory");
    for file in ["main.sha", "sis_policy.sha"] {
        fs::copy(source_dir.join(file), work.join(file)).expect("copy SIS module fixture");
    }
    work
}

fn run_module_gate() -> Output {
    let work = prepare_module_work("modules_gate");
    Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(work.join("main.sha"))
        .args([
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ])
        .current_dir(&work)
        .output()
        .expect("run multi-file SIS gate cell")
}

fn run_local_module_runtime() -> Output {
    let root = repo_root();
    let work = prepare_module_work("modules_runtime");
    let llvm = root
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc")
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc");
    let w64 = root.join("w64devkit");
    assert!(llvm.join("bin").is_dir(), "bundled LLVM is missing");
    assert!(w64.join("bin").is_dir(), "bundled w64devkit is missing");

    let old_path = env::var_os("PATH").unwrap_or_default();
    let mut path_entries = vec![llvm.join("bin"), w64.join("bin")];
    path_entries.extend(env::split_paths(&old_path));
    let path = env::join_paths(path_entries).expect("compose module runtime PATH");

    Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(work.join("main.sha"))
        .arg("--dump-gate-report")
        .current_dir(&work)
        .env("SHAHIN_LLVM_PREFIX", &llvm)
        .env("SHAHIN_W64DEVKIT", &w64)
        .env("PATH", path)
        .env("TEMP", &work)
        .env("TMP", &work)
        .env("TMPDIR", &work)
        .output()
        .expect("run multi-file SIS runtime cell")
}

#[test]
fn multi_file_sis_import_and_gate_are_accepted() {
    let output = run_module_gate();
    let text = combined(&output);
    assert!(
        output.status.success(),
        "multi-file SIS gate failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(
        stat_value(&text, "dblfree_sites_checked").unwrap_or(0) >= 4,
        "release/access site coverage fell below four:\n{text}"
    );
    for evidence in [
        "uam_checked=2",
        "moves_classified=2",
        "drop_sites_checked=2",
        "dblfree_unanchored=0",
    ] {
        assert!(text.contains(evidence), "missing {evidence}:\n{text}");
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn multi_file_sis_full_runtime_executes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_module_runtime();
    let text = combined(&output);
    assert!(
        output.status.success(),
        "multi-file SIS runtime failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.contains("dblfree_unanchored=0"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "21"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "7"), "{text}");
}
#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn arena_dynamic_array_allocation_and_length_run() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_runtime(
        "probes/dynamic_array_length.sha",
        &["--arena", "--dump-gate-report"],
    );
    let text = combined(&output);
    assert!(
        output.status.success(),
        "Arena dynamic-array runtime failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.contains("dblfree_unanchored=0"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "5"), "{text}");
}

#[test]
fn explicit_unsafe_block_is_accepted_by_the_frontend_and_gate() {
    let output = run_positive("probes/unsafe_block_probe.sha");
    let text = combined(&output);
    assert!(output.status.success(), "unsafe-block cell failed:\n{text}");
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
}
#[test]
fn generic_identity_legacy_gate_accepts() {
    let output = run_positive("probes/generic_identity.sha");
    let text = combined(&output);
    assert!(
        output.status.success(),
        "legacy generic identity gate failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn generic_identity_legacy_runtime_executes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_runtime("probes/generic_identity.sha", &["--dump-gate-report"]);
    let text = combined(&output);
    assert!(
        output.status.success(),
        "legacy generic identity runtime failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.lines().any(|line| line.trim() == "42"), "{text}");
}

#[test]
fn arena_generic_identity_with_concrete_copy_type_passes_drop_gate() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    let output = run_local_runtime(
        "probes/generic_identity.sha",
        &["--arena", "--dump-gate-report"],
    );
    let text = combined(&output);
    assert!(
        output.status.success(),
        "concrete Number specialization of generic identity should not require a Drop site:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.contains("drop_sites_checked=0"), "{text}");
    assert!(text.contains("drop_violation=0"), "{text}");
}

#[test]
fn dynamic_array_set_get_passes_the_legacy_ownership_gate() {
    let output = run_positive("probes/dynamic_array_set_get.sha");
    let text = combined(&output);
    assert!(
        output.status.success(),
        "dynamic-array set/get gate failed:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    assert!(text.contains("dblfree_unanchored=0"), "{text}");
}

#[test]
fn unimplemented_dynamic_array_mutators_are_rejected_explicitly() {
    for file in [
        "probes/dynamic_array_grow.sha",
        "probes/dynamic_array_insert_remove.sha",
    ] {
        let output = run_positive(file);
        let text = combined(&output);
        assert!(
            !output.status.success(),
            "{file} must not be accepted before implementation:\n{text}"
        );
        assert!(
            text.contains("E20024"),
            "{file} must produce the explicit unsupported-builtin diagnostic:\n{text}"
        );
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn dynamic_array_set_get_executes_on_legacy_and_arena() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for extra_args in [
        &["--dump-gate-report"][..],
        &["--arena", "--dump-gate-report"][..],
    ] {
        let output = run_local_runtime("probes/dynamic_array_set_get.sha", extra_args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "dynamic-array set/get runtime failed for {extra_args:?}:\n{text}"
        );
        assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
        assert!(text.contains("dblfree_unanchored=0"), "{text}");
        assert!(text.lines().any(|line| line.trim() == "42"), "{text}");
    }
}

#[test]
fn unsupported_list_and_hashmap_operations_are_rejected_explicitly() {
    let list = run_positive("probes/linked_list_push.sha");
    let list_text = combined(&list);
    assert!(
        !list.status.success(),
        "linked-list operations must not be accepted without ownership support:\n{list_text}"
    );
    assert!(
        list_text.contains("E30010"),
        "missing ownership-signature diagnostic for generic list functions:\n{list_text}"
    );
    assert!(
        list_text.contains("E20004"),
        "unknown list length must not be accepted:\n{list_text}"
    );

    let map = run_positive("probes/hashmap_insert_count.sha");
    let map_text = combined(&map);
    assert!(
        !map.status.success(),
        "hash-map operations must not be accepted without an implementation:\n{map_text}"
    );
    assert!(
        map_text.contains("E20024"),
        "missing explicit unsupported-builtin diagnostic for hash-map functions:\n{map_text}"
    );
}

#[test]
fn enum_match_inside_if_exposes_uninitialized_mir_regression() {
    let output = run_positive("probes/nested_match_if_uninitialized.sha");
    let text = combined(&output);
    assert!(
        !output.status.success(),
        "nested enum match/if reproducer must expose the current diagnostic:\n{text}"
    );
    assert!(
        text.contains("E40001"),
        "expected MIR uninitialized-local diagnostic:\n{text}"
    );
}

#[test]
fn standalone_enum_match_control_passes_the_ownership_gate() {
    let output = run_positive("probes/sis_core_standalone_match.sha");
    let text = combined(&output);
    assert!(
        output.status.success(),
        "standalone enum-match control must pass:\n{text}"
    );
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
}
