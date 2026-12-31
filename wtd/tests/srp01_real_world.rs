//! SRP-01: real-world SIS ownership regression cells.
//!
//! Positive gate cells stop after MIR and do not depend on LLVM/GCC. Ignored
//! cells exercise local runtime paths with the bundled Windows LLVM/w64devkit
//! toolchain and must be run explicitly (`-- --ignored`).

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
    // Toolchain roots: the environment contract first (setup_env.ps1 exports
    // SHAHIN_LLVM_PREFIX / SHAHIN_W64DEVKIT), then the repo layouts — with and
    // without the extra nesting level the tarball sometimes extracts to.
    const LLVM_DIR: &str = "clang+llvm-18.1.0-x86_64-pc-windows-msvc";
    let llvm = [
        std::env::var_os("SHAHIN_LLVM_PREFIX").map(PathBuf::from),
        Some(root.join(LLVM_DIR)),
        Some(root.join(LLVM_DIR).join(LLVM_DIR)),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.join("bin").is_dir());
    // POSIX hosts use the LLVM tools on PATH when SHAHIN_LLVM_PREFIX is unset;
    // Windows requires the bundled toolchain.
    #[cfg(target_os = "windows")]
    let llvm = Some(llvm.unwrap_or_else(|| {
        panic!("bundled LLVM toolchain not found: set SHAHIN_LLVM_PREFIX or extract {LLVM_DIR}")
    }));
    let w64 = [std::env::var_os("SHAHIN_W64DEVKIT").map(PathBuf::from)]
        .into_iter()
        .flatten()
        .chain(
            fs::read_dir(&root)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("w64devkit")
                })
                .map(|e| e.path()),
        )
        .find(|p| p.join("bin").is_dir());
    #[cfg(target_os = "windows")]
    let w64 = Some(w64.unwrap_or_else(|| {
        panic!("bundled w64devkit not found: set SHAHIN_W64DEVKIT to a root containing bin")
    }));

    fs::create_dir_all(&work).expect("create SRP-01 runtime directory");
    let mut path_entries: Vec<PathBuf> = Vec::new();
    if let Some(llvm) = &llvm {
        assert!(
            llvm.join("bin").is_dir(),
            "bundled LLVM bin directory is missing: {}",
            llvm.display()
        );
        path_entries.push(llvm.join("bin"));
    }
    if let Some(w64) = &w64 {
        assert!(
            w64.join("bin").is_dir(),
            "bundled w64devkit bin directory is missing: {}",
            w64.display()
        );
        path_entries.push(w64.join("bin"));
    }

    let old_path = env::var_os("PATH").unwrap_or_default();
    path_entries.extend(env::split_paths(&old_path));
    let path = env::join_paths(path_entries).expect("compose runtime PATH");

    let source = root.join("tests").join("srp01").join(file);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source)
        .args(extra_args)
        .current_dir(&work)
        .env("PATH", path)
        .env("TEMP", &work)
        .env("TMP", &work)
        .env("TMPDIR", &work);
    if let Some(llvm) = &llvm {
        cmd.env("SHAHIN_LLVM_PREFIX", llvm);
    }
    if let Some(w64) = &w64 {
        cmd.env("SHAHIN_W64DEVKIT", w64);
    }
    cmd.output()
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
fn banking_core_gate_accepts_the_serial_in_memory_slice() {
    let output = run_positive("banking_core.sha");
    let text = combined(&output);

    assert!(
        output.status.success(),
        "simulated banking core must pass through MIR and the ownership gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "simulated banking core must be accepted by the gate:\n{text}"
    );
    assert!(
        !text.contains("[GATE-REPORT] verdict=Unavailable")
            && !text.contains("[GATE-REPORT] verdict=Reject"),
        "the banking core must not hide an unavailable or rejected ownership verdict:\n{text}"
    );
    // B4 (Option B / #21, PREREGISTRATION_B4 §5 — restated WITH disclosure,
    // empirical gate passed first on debug ba9ae886 + release b6a9ec5a):
    // the old pin "0 indexed stores checked" froze the Form-1 literal-init
    // evidence gap. B4 records a Set fact per literal `shahin_array_set` in
    // BOTH lowerers, so the gate now honestly checks all 4 literal stores
    // (const index within length, no live-borrow conflict). Accept preserved;
    // runtime output 70/80/150/30/30/1/2 verified; dblfree_violation=0.
    //
    // B1 (PREREGISTRATION_B1 §5 — restated WITH disclosure, empirical gate
    // passed first on the B22-orphan-corrected debug 733d751d + release
    // 37a8d76b): Form-2 projected field stores are NOW consumed by the single
    // gate authority (evaluate_element_store), bounds+borrow-aware. This slice
    // has 6 Form-2 stores, all const-index within length with no live-borrow
    // conflict ⇒ all 6 validated, Accept preserved (measured on BOTH routes;
    // run_positive here exercises Legacy). The Form-1 count ("4 indexed stores
    // checked") is UNCHANGED — B1 adds a separate form2_* counter axis and does
    // not merge the two forms.
    assert!(
        text.contains("4 indexed stores checked"),
        "B4: the four literal-init stores must now be checked by the gate:\n{text}"
    );
    assert!(
        text.contains("form2 candidates=6 checked=6 validated=6"),
        "B1: all six Form-2 projected field stores must be consumed and validated by the gate:\n{text}"
    );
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

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn banking_core_transfer_and_ledger_invariants_execute() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("banking_core.sha", &args);
        let text = combined(&output);

        assert!(
            output.status.success(),
            "{route} simulated banking core must compile, link, and run:\n{text}"
        );
        assert!(
            text.contains("[GATE-REPORT] verdict=Accept"),
            "{route} gate must retain the existing verdict:\n{text}"
        );
        if route == "Arena" {
            // B4 restatement (disclosure in the gate cell above): the Arena
            // route checks the 4 literal-init Set facts.
            assert!(
                text.contains("4 indexed stores checked"),
                "B4: the four literal-init stores are checked:\n{text}"
            );
            // B1 restatement (disclosure in the gate cell above): the Form-2
            // write-through is NOW gate evidence — all 6 projected stores are
            // consumed and validated on the Arena route too (Accept preserved,
            // output 70/80/150/30/30/1/2 unchanged, dblfree_violation=0).
            assert!(
                text.contains("form2 candidates=6 checked=6 validated=6"),
                "B1: the six Form-2 projected field stores are validated at runtime:\n{text}"
            );
        }

        let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect();
        let expected = ["70", "80", "150", "30", "30", "1", "2"];
        assert!(
            lines.windows(expected.len()).any(|window| {
                window
                    .iter()
                    .map(String::as_str)
                    .eq(expected.iter().copied())
            }),
            "{route} expected balances 70/80, conserved total 150, balanced ledger 30/30, one accepted transfer and two rejections:\n{text}"
        );
    }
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
fn dynamic_array_grow_passes_the_legacy_ownership_gate() {
    let grow = run_positive("probes/dynamic_array_grow.sha");
    let grow_text = combined(&grow);
    assert!(
        grow.status.success(),
        "dynamic-array growth must pass through MIR and the gate:\n{grow_text}"
    );
    assert!(
        grow_text.contains("[GATE-REPORT] verdict=Accept"),
        "{grow_text}"
    );
    for evidence in [
        "dblfree_unanchored=0",
        "drop_violation=0",
        "dblfree_violation=0",
        "false_move=0",
        "false_copy=0",
    ] {
        assert!(grow_text.contains(evidence), "{evidence}\n{grow_text}");
    }

    let shifted = run_positive("probes/dynamic_array_insert_remove.sha");
    let shifted_text = combined(&shifted);
    assert!(
        shifted.status.success(),
        "numeric shifted insertion/removal must pass through MIR and the gate:\n{shifted_text}"
    );
    assert!(
        shifted_text.contains("[GATE-REPORT] verdict=Accept"),
        "{shifted_text}"
    );
    for evidence in [
        "dblfree_unanchored=0",
        "drop_violation=0",
        "dblfree_violation=0",
        "false_move=0",
        "false_copy=0",
    ] {
        assert!(
            shifted_text.contains(evidence),
            "{evidence}\n{shifted_text}"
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

/// Restated 2026-11-10 (was: pin E40001 for the nested-match-in-if reproducer).
///
/// Measured root: the match is EXHAUSTIVE over the closed enum and `مسموح` is
/// initialized before the `اذا`, so the E40001 was a false reject produced by
/// the phantom `Goto(merge)` after the last arm (AO-LEGACY-MATCH-EXHAUSTIVE-
/// FALLTHROUGH-01, #179): the merge path never wrote the arm result temp and
/// the maybe-uninit engines read every such path. With the exhaustiveness
/// proof emitting `Unreachable`, the program is valid on BOTH routes —
/// measured on binary c1ae4ccd: legacy rc=0 verdict=Accept prints `1`;
/// arena rc=0 verdict=Accept prints `1` (`.temp/regress/nestedif.*.log`).
///
/// This cell now pins the corrected behavior (success + Accept + output `1`),
/// not the absence of a diagnostic: the non-exhaustive counterpart is still
/// rejected with E40001 in `ao_nested_enum_fallthrough::non_exhaustive_used_
/// match_is_still_rejected_on_legacy`, so the maybe-uninit axis stays armed.
#[test]
fn enum_match_inside_if_lowers_without_false_uninitialized_diagnostic() {
    let output = run_positive("probes/nested_match_if_uninitialized.sha");
    let text = combined(&output);
    assert!(
        output.status.success(),
        "exhaustive match inside اذا must lower cleanly after the #179 \
         fall-through repair:\n{text}"
    );
    assert!(
        !text.contains("errorE40001"),
        "no maybe-uninit report may remain on this exhaustively-assigned path:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "the gate must accept the corrected workload:\n{text}"
    );
    // Execution is pinned by the ignored runtime cell below (`--stop-after mir`
    // here deliberately produces no program output).

    // Arena cross-check: same source, same corrected MIR verdict.
    let arena = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(["--arena", "--stop-after", "mir", "--dump-gate-report"])
        .arg(
            repo_root()
                .join("tests")
                .join("srp01")
                .join("probes/nested_match_if_uninitialized.sha"),
        )
        .current_dir(repo_root())
        .output()
        .expect("run Shahin arena nested-match-if cell");
    let arena_text = combined(&arena);
    assert!(
        arena.status.success(),
        "arena must also lower the corrected workload:\n{arena_text}"
    );
    assert!(
        arena_text.contains("verdict=Accept"),
        "arena gate must accept:\n{arena_text}"
    );
    assert!(
        !arena_text.contains("errorE40001"),
        "arena must not report maybe-uninit on this path:\n{arena_text}"
    );
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn nested_match_inside_if_executes_and_prints_one_on_both_routes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("probes/nested_match_if_uninitialized.sha", &args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "{route} must compile, link, and run after the #179 repair:\n{text}"
        );
        assert!(
            !text.contains("errorE40001"),
            "{route} must not report maybe-uninit:\n{text}"
        );
        let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect();
        assert!(
            lines.iter().any(|l| l == "1"),
            "{route} must print مسموح=1:\n{text}"
        );
    }
}

/// AO-MATCH-SCRUTINEE-TEMP-LEAK-01 (measured 2026-11-10): the owned scrutinee
/// temporary of a `طابق` over a drop-registering builtin enum, nested inside
/// `اذا`. Its only owner is the match expression; before the repair both
/// routes left it alive nowhere — legacy excluded it as the block's trailing
/// expression (`locals_before_last`), and the arena lowering of the normalized
/// pattern-conditional never scheduled it at all — so the gate reported the
/// local as owned, moved nowhere, dropped nowhere (`OGA-DROP-MISSING-DROP`).
/// The temporary now dies on the single continuation every fall-through arm
/// reaches, recorded in `scope_dropped` / `scoped_drop_locals`.
///
/// The pin is route-agnostic on purpose: exactly ONE destruction of the enum
/// temporary per program, while the Str payload of `فشل(خ)` stays a separate
/// drop (the arena schedules that payload on each alternate arm, legacy once
/// on the printed path). Both are real gate drop records, not absence pins.
#[test]
fn match_scrutinee_temporary_is_dropped_exactly_once_on_both_routes() {
    for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
        let source = repo_root()
            .join("tests")
            .join("srp01")
            .join("probes/match_scrutinee_temp_nested.sha");
        let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
        let output = command
            .args(&extra)
            .args([
                "--stop-after",
                "mir",
                "--dump-gate-report",
                "--dump-gate-records",
            ])
            .arg(&source)
            .current_dir(repo_root())
            .output()
            .expect("run Shahin match-scrutinee-temp cell");
        let text = combined(&output);

        assert!(
            output.status.success(),
            "{route} must accept a match over an owned scrutinee temporary:\n{text}"
        );
        assert!(
            text.contains("[GATE-REPORT] verdict=Accept"),
            "{route} gate must accept:\n{text}"
        );
        assert!(
            !text.contains("OGA-DROP-MISSING-DROP"),
            "{route} must not report the scrutinee temporary as dropped nowhere:\n{text}"
        );
        assert!(
            text.contains("drop_gap=0") && text.contains("drop_violation=0"),
            "{route} must show clean drop evidence:\n{text}"
        );

        // `ty=7` is the Str payload of `فشل(خ)`; anything else among the drop
        // records is the enum temporary. Exactly one such record proves the
        // temporary's lifetime ends where the match value is produced, without
        // pinning the route-specific enum-instance TypeId (17 legacy / 14 arena).
        let drop_records: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("[GATE-REC-DROP]"))
            .collect();
        let enum_temp_drops = drop_records
            .iter()
            .filter(|line| !line.contains("ty=7 "))
            .count();
        let payload_drops = drop_records
            .iter()
            .filter(|line| line.contains("ty=7 "))
            .count();
        assert_eq!(
            enum_temp_drops, 1,
            "{route} must record exactly one destruction of the enum scrutinee temporary, got:\n{text}"
        );
        assert!(
            payload_drops >= 1,
            "{route} must still destroy the bound Str payload:\n{text}"
        );
    }
}

/// Same temporary, second shape: the `اذا` body continues after the match.
/// A stale slot or an early sweep would either leak the temp or destroy the
/// following statement's storage; both routes must accept and the gate record
/// must still show exactly one enum-temp destruction.
#[test]
fn match_scrutinee_temporary_followed_by_statement_is_dropped_once() {
    for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
        let source = repo_root()
            .join("tests")
            .join("srp01")
            .join("probes/match_scrutinee_temp_followed.sha");
        let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
        let output = command
            .args(&extra)
            .args([
                "--stop-after",
                "mir",
                "--dump-gate-report",
                "--dump-gate-records",
            ])
            .arg(&source)
            .current_dir(repo_root())
            .output()
            .expect("run Shahin match-scrutinee-temp-followed cell");
        let text = combined(&output);

        assert!(
            output.status.success(),
            "{route} must accept the followed-shape match:\n{text}"
        );
        assert!(
            text.contains("[GATE-REPORT] verdict=Accept"),
            "{route} gate must accept:\n{text}"
        );
        assert!(
            !text.contains("OGA-DROP-MISSING-DROP"),
            "{route} must not leak the scrutinee temporary:\n{text}"
        );
        let enum_temp_drops = text
            .lines()
            .filter(|line| line.starts_with("[GATE-REC-DROP]"))
            .filter(|line| !line.contains("ty=7 "))
            .count();
        assert_eq!(
            enum_temp_drops, 1,
            "{route} must record exactly one enum-temp destruction:\n{text}"
        );
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn match_scrutinee_temporary_executes_on_both_routes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (file, expected) in [
        ("probes/match_scrutinee_temp_nested.sha", vec!["7"]),
        ("probes/match_scrutinee_temp_followed.sha", vec!["7", "101"]),
    ] {
        for (route, args) in [
            ("Legacy", vec!["--dump-gate-report"]),
            ("Arena", vec!["--arena", "--dump-gate-report"]),
        ] {
            let output = run_local_runtime(file, &args);
            let text = combined(&output);
            assert!(
                output.status.success(),
                "{route} {file} must compile, link, and run:\n{text}"
            );
            let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .map(str::to_owned)
                .collect();
            for want in &expected {
                assert!(
                    lines.iter().any(|l| l == want),
                    "{route} {file} must print {want}:\n{text}"
                );
            }
        }
    }
}

/// AO-ARENA-BOXED-ELEMENT-BORROW-01 (measured 2026-11-10): `&متحرك` of an
/// array element whose slot is boxed (struct/enum/optional). The runtime slot
/// holds a POINTER to the element, so the slot address `shahin_array_element_ref`
/// returns is not a referent of the element type. The arena carrier used to
/// serve the place: the gate printed Accept and the produced program printed
/// `100` and then a garbage value before dying 0xc0000374 (heap corruption).
/// This is a capability boundary, not an ownership verdict — both routes must
/// refuse and produce no artifact, each with its own named diagnostic.
#[test]
fn boxed_element_borrow_is_refused_on_both_routes_without_an_artifact() {
    let legacy = run_positive("probes/blocked_boxed_element_borrow.sha");
    let legacy_text = combined(&legacy);
    assert!(
        !legacy.status.success(),
        "legacy must refuse a borrow of a boxed element, not emit an executable:\n{legacy_text}"
    );
    assert!(
        legacy_text.contains("[errorE40009]")
            && legacy_text.contains("AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01"),
        "legacy must name the unnameable element place:\n{legacy_text}"
    );

    let source = repo_root()
        .join("tests")
        .join("srp01")
        .join("probes/blocked_boxed_element_borrow.sha");
    let arena = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(["--arena", "--stop-after", "mir", "--dump-gate-report"])
        .arg(&source)
        .current_dir(repo_root())
        .output()
        .expect("run Shahin arena boxed-element-borrow cell");
    let arena_text = combined(&arena);
    assert!(
        !arena.status.success(),
        "arena must fail closed on a boxed element borrow:\n{arena_text}"
    );
    assert!(
        arena_text.contains("AO-ARENA-BOXED-ELEMENT-BORROW-01"),
        "arena must emit its named refusal:\n{arena_text}"
    );
    // The walk runs before lowering, so it may still print its own verdict;
    // what must not exist is a compiled result. The fatal lowering refusal is
    // the artifact gate, and `--force` is the only way past it.
    assert!(
        arena_text.contains("فشل تحويل") || arena_text.contains("الإنزال مُغلق"),
        "arena lowering must declare the closed refusal:\n{arena_text}"
    );
}

/// Control for the refusal above: an INLINE element slot (عدد) holds the value
/// itself, so the slot address is real storage and the borrow stays supported
/// on both routes — with the borrow and deref-store axes actually exercised.
#[test]
fn inline_element_borrow_stays_supported_on_both_routes() {
    let legacy = run_positive("probes/inline_element_borrow.sha");
    let legacy_text = combined(&legacy);
    assert!(
        legacy.status.success(),
        "legacy must keep serving an inline element borrow:\n{legacy_text}"
    );
    assert!(
        legacy_text.contains("[GATE-REPORT] verdict=Accept"),
        "legacy gate must accept:\n{legacy_text}"
    );
    assert!(
        legacy_text.contains("deref_store_checked=1")
            && legacy_text.contains("deref_store_violations=0"),
        "legacy must exercise a real store through the reference:\n{legacy_text}"
    );

    let source = repo_root()
        .join("tests")
        .join("srp01")
        .join("probes/inline_element_borrow.sha");
    let arena = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args([
            "--arena",
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ])
        .arg(&source)
        .current_dir(repo_root())
        .output()
        .expect("run Shahin arena inline-element-borrow cell");
    let arena_text = combined(&arena);
    assert!(
        arena.status.success(),
        "arena must keep serving an inline element borrow:\n{arena_text}"
    );
    assert!(
        arena_text.contains("verdict=accept") || arena_text.contains("verdict=Accept"),
        "arena gate must accept:\n{arena_text}"
    );
    assert!(
        arena_text.contains("deref_store_checked=1")
            && arena_text.contains("deref_store_violations=0"),
        "arena must exercise a real store through the reference:\n{arena_text}"
    );
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn inline_element_borrow_executes_on_both_routes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("probes/inline_element_borrow.sha", &args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "{route} must compile, link, and run the inline element borrow:\n{text}"
        );
        let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect();
        assert!(
            lines.iter().any(|l| l == "11") && lines.iter().any(|l| l == "20"),
            "{route} must print 11 and 20 (deposit reaches the element, sibling intact):\n{text}"
        );
    }
}

/// AO-LEGACY-BORROW-REGION-VID-COLLISION-01 (measured 2026-11-10): a legal
/// `&متحرك` of a struct local was accepted or rejected depending on how many
/// locals were declared BEFORE it. The legacy MIR region bookkeeping took the
/// borrow's region id from `mir.borrows.len()` — the borrow COUNT of the whole
/// function — while the referent's id was the raw local number. In a function
/// with exactly one borrow that count is 1, which is also the `fn_body`
/// universal region, so the mutable-borrow invariance compared a universal
/// region against a local id. A struct in local 0 or 1 collided with 'static /
/// fn_body and passed; a struct in local 2 or higher matched no region
/// relation and was false-rejected (E40001). The two fixtures are the same
/// program modulo that numbering. Both must be accepted on both routes with
/// the borrow and deref-store axes actually exercised.
#[test]
fn single_mutable_borrow_verdict_does_not_depend_on_local_numbering() {
    for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
        for file in [
            "probes/borrow_region_vid_early_local.sha",
            "probes/borrow_region_vid_late_local.sha",
        ] {
            let source = repo_root().join("tests").join("srp01").join(file);
            let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
                .args(&extra)
                .args(["--stop-after", "mir", "--dump-gate-report"])
                .arg(&source)
                .current_dir(repo_root())
                .output()
                .expect("run Shahin single-mutable-borrow cell");
            let text = combined(&output);

            assert!(
                output.status.success(),
                "{route} {file} must accept one mutable borrow of a struct local:\n{text}"
            );
            assert!(
                !text.contains("E40001"),
                "{route} {file} must not raise a region-liveness rejection:\n{text}"
            );
            assert!(
                text.contains("verdict=Accept") || text.contains("verdict=accept"),
                "{route} {file} gate must accept:\n{text}"
            );
            assert!(
                text.contains("deref_store_checked=1") && text.contains("deref_store_violations=0"),
                "{route} {file} must record the store through the reference:\n{text}"
            );
        }
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn single_mutable_borrow_runs_on_both_routes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (file, expected) in [
        ("probes/borrow_region_vid_early_local.sha", "15"),
        ("probes/borrow_region_vid_late_local.sha", "18"),
    ] {
        for (route, args) in [
            ("Legacy", vec!["--dump-gate-report"]),
            ("Arena", vec!["--arena", "--dump-gate-report"]),
        ] {
            let output = run_local_runtime(file, &args);
            let text = combined(&output);
            assert!(
                output.status.success(),
                "{route} {file} must compile, link, and run:\n{text}"
            );
            let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .map(str::to_owned)
                .collect();
            assert!(
                lines.iter().any(|l| l == expected),
                "{route} {file} must print {expected} (the deposit reached the field):\n{text}"
            );
        }
    }
}

/// P01 milestone 1 (measured 2026-11-10): the realistic banking workload must
/// not merely be accepted — its acceptance must carry real ownership evidence.
/// This cell pins the axes the program actually exercises: two authentic
/// borrows (`&متحرك` deposit + shared compare), one true Move (the customer
/// name into the record), one store through a mutable reference, and clean
/// drop/double-free/deref-store counters on BOTH routes.
#[test]
fn banking_v2_gate_carries_real_borrow_move_and_store_evidence() {
    for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
        let source = repo_root()
            .join("tests")
            .join("srp01")
            .join("banking_v2.sha");
        let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .args(&extra)
            .args([
                "--stop-after",
                "mir",
                "--dump-gate-report",
                "--dump-gate-records",
            ])
            .arg(&source)
            .current_dir(repo_root())
            .output()
            .expect("run Shahin banking-v2 gate cell");
        let text = combined(&output);

        assert!(
            output.status.success(),
            "{route} banking workload must pass through MIR and the gate:\n{text}"
        );
        assert!(
            text.contains("verdict=Accept") || text.contains("verdict=accept"),
            "{route} banking workload must be accepted:\n{text}"
        );
        assert!(
            !text.contains("verdict=Reject") && !text.contains("verdict=Unavailable"),
            "{route} acceptance must not hide a rejected or unavailable ownership verdict:\n{text}"
        );
        for evidence in [
            "borrows_checked=2",
            "uam_checked=1",
            "moves_classified=1",
            "deref_store_checked=1",
            "deref_store_violations=0",
            "drop_gap=0",
            "drop_violation=0",
            "dblfree_gap=0",
            "dblfree_violation=0",
        ] {
            assert!(
                text.contains(evidence),
                "{route} banking evidence is missing {evidence}:\n{text}"
            );
        }
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn banking_v2_full_scenario_executes_on_both_routes() {
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("banking_v2.sha", &args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "{route} banking workload must compile, link, and run:\n{text}"
        );
        assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");

        let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect();
        // اسم العميل، رصيد الحسابين، مجموعهما، مجموعا القيد، الطلبات المقبولة
        // والمرفوضة، ثم رصيد الحساب النقدي بعد الإيداع عبر المرجع المتحرك.
        let expected = ["سالم", "85", "80", "165", "30", "30", "1", "2", "15"];
        assert!(
            lines.windows(expected.len()).any(|window| window
                .iter()
                .map(String::as_str)
                .eq(expected.iter().copied())),
            "{route} banking scenario must print {expected:?} in order:\n{text}"
        );
    }
}

/// P01 targeted ownership mutations over the banking shapes. Each fixture is a
/// single-defect mutation of code the accepted workload contains; each must be
/// refused with its own named gate evidence on BOTH routes, so the acceptance
/// of `banking_v2.sha` cannot be explained by the gate being asleep.
#[test]
fn banking_mutations_are_rejected_with_named_evidence() {
    for (file, witness) in [
        ("probes/banking_mut_uam_text_move.sha", "OGA-UAM-USE"),
        (
            "probes/banking_mut_shared_ref_store.sha",
            "OGA-DEREF-STORE-SHARED-REF",
        ),
    ] {
        for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
            let source = repo_root().join("tests").join("srp01").join(file);
            let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
                .args(&extra)
                .args(["--stop-after", "mir", "--dump-gate-report"])
                .arg(&source)
                .current_dir(repo_root())
                .output()
                .expect("run Shahin banking mutation cell");
            let text = combined(&output);

            assert!(
                !output.status.success(),
                "{route} mutated banking program {file} must be refused:\n{text}"
            );
            assert!(
                text.contains("verdict=Reject"),
                "{route} {file} must carry a terminal Reject:\n{text}"
            );
            assert!(
                text.contains(witness),
                "{route} {file} must name {witness}:\n{text}"
            );
        }
    }
}

/// P01 Option A + B4 + B1 + B1b (Option B / #21, PREREGISTRATION_B1B §5 —
/// restated WITH disclosure after the B1b gate/runtime evidence passed).
///
/// This is the LOOP-index probe (`لكل فهرس … حسابات[فهرس].رصيد = …`). B1 turned
/// Form-2 consumption ON inside the single gate authority and made the
/// loop-carried index fail-closed Unavailable; **B1b now proves the canonical
/// loop counter** (`فهرس` initialised from a non-negative constant, stepped by
/// +1, guarded by `فهرس <= 2`, every path to the store crossing that guard) so
/// the projected store is Validated and the verdict is Accept. The constant-index
/// sibling `indexed_field_store_static.sha` remains a separate positive witness
/// (form2 4/4) in its own cell below.
///
/// UNCHANGED by B1b (byte-identical to B1): the Form-1 literal-init count
/// ("3 indexed stores checked"), the projected-store SHADOW census
/// (facts=2 validated=2 unavailable=0 derived_sites=2 orphan_sites=0 — the
/// shadow validator is shared but the shadow REPORTER still carries no gate
/// authority), the shadow-off control's verdict/authority equality, and the
/// MIR lowering (element_box handle + exactly 3 literal `mutation: Set(`).
#[test]
fn indexed_field_store_loop_probe_is_accepted_with_proven_counter_bounds_and_unchanged_shadow() {
    for (route, extra) in [("Legacy", Vec::new()), ("Arena", vec!["--arena"])] {
        let root = repo_root();
        let source = root
            .join("tests")
            .join("srp01")
            .join("probes")
            .join("indexed_field_store.sha");
        let dump = root
            .join("target")
            .join("srp01-mir")
            .join(format!("indexed_field_store.{route}.mir"));
        fs::create_dir_all(dump.parent().expect("MIR dump parent"))
            .expect("create MIR dump directory");

        let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .args(&extra)
            .args(["--stop-after", "mir", "--dump-before"])
            .arg(&dump)
            .args([
                "--dump-gate-report",
                "--dump-gate-records",
                "--dump-projected-store-shadow",
            ])
            .arg(&source)
            .current_dir(&root)
            .output()
            .expect("run Shahin indexed-field-store probe");
        let text = combined(&output);

        // B1b: the canonical loop bound is proven by induction ⇒ Accept.
        assert_eq!(
            output.status.code(),
            Some(0),
            "{route} the proven loop-index Form-2 store must pass the gate and stop after MIR (rc=0):\n{text}"
        );
        assert!(
            text.contains("[GATE-REPORT] verdict=Accept"),
            "{route} the loop probe must be accepted once the counter bounds are proven:\n{text}"
        );
        assert!(
            !text.contains("verdict=Unavailable") && !text.contains("verdict=Reject"),
            "{route} the verdict must be exactly Accept (no hidden Unavailable/Reject):\n{text}"
        );
        assert!(
            text.contains("code=OGA-ELEMENT-BORROW-CONFLICT") && text.contains("status=Satisfied"),
            "{route} the element-access obligation must be Satisfied:\n{text}"
        );
        assert!(
            text.contains("form2 candidates=2 checked=2 validated=2 unavailable=0"),
            "{route} B1b: both the const-index and the bound-proven loop-index store are validated:\n{text}"
        );
        assert!(
            !text.contains("element index is not proven"),
            "{route} the loop index is now proven; the B1 gap must be gone:\n{text}"
        );
        // Form-1 count UNCHANGED by B1 (separate counter axis, forms not merged).
        assert!(
            text.contains("3 indexed stores checked"),
            "{route} B4: the 3 literal-init Form-1 stores remain checked; B1 does not merge the forms:\n{text}"
        );
        let census = text
            .lines()
            .find(|line| line.starts_with("[PROJECTED-STORE-SHADOW-CENSUS]"))
            .expect("shadow census must be emitted");
        for (key, expected) in [
            ("facts", 2),
            ("validated", 2),
            ("unavailable", 0),
            ("derived_sites", 2),
            ("orphan_sites", 0),
        ] {
            assert_eq!(
                stat_value(census, key),
                Some(expected),
                "{route}: {key}: {census}"
            );
        }

        let baseline = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .args(&extra)
            .args([
                "--stop-after",
                "mir",
                "--dump-gate-report",
                "--dump-gate-records",
            ])
            .arg(&source)
            .current_dir(&root)
            .output()
            .expect("run shadow-off control");
        let baseline_text = combined(&baseline);
        assert_eq!(baseline.status.code(), output.status.code());
        assert!(!baseline_text.contains("[PROJECTED-STORE-SHADOW-"));
        let authority = |value: &str| {
            value
                .lines()
                .filter(|line| line.starts_with("[GATE-"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert!(!authority(&text).is_empty());
        assert_eq!(
            authority(&baseline_text),
            authority(&text),
            "{route}: shadow changed gate output"
        );

        let mir = fs::read_to_string(&dump).expect("read MIR dump");
        assert!(
            mir.contains("shahin_array_element_box"),
            "{route} the write must be lowered through an element handle:\n{mir}"
        );
        // B4 + B1 (disclosure above): the 3 literal-init Form-1 Set facts live
        // in `element_store_facts` and appear as `mutation: Set(`. The Form-2
        // projected stores live in a SEPARATE vec (`projected_field_store_facts`,
        // shadow census facts=2 above) and are NOW consumed by the B1 gate — they
        // never appear as `mutation: Set(`, so this Form-1 count stays exactly 3.
        assert_eq!(
            mir.matches("mutation: Set(").count(),
            3,
            "{route} B4: exactly the 3 literal-init Form-1 Set facts must be recorded:\n{mir}"
        );
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn indexed_field_store_loop_probe_executes_on_both_routes() {
    // B1b (PREREGISTRATION_B1B §5): the canonical loop bound is proven, so the
    // loop-index probe is Accept, compiles/links/runs, and produces the SAME
    // semantic output 47/35/0/2 as the constant-index sibling. This restates
    // the B1 fail-closed runtime pin in the positive direction with disclosure;
    // the negative shapes live in `tests/b1b_loop_bounds_controls.rs`.
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("probes/indexed_field_store.sha", &args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "{route} the bound-proven loop-index probe must compile, link, and run:\n{text}"
        );
        assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
        assert!(
            text.contains("form2 candidates=2 checked=2 validated=2"),
            "{route} both Form-2 stores (const + proven loop index) must be validated:\n{text}"
        );
        assert!(text.contains("dblfree_violation=0"), "{text}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<_> = stdout.lines().map(str::trim).map(str::to_owned).collect();
        // updated field, third element, sibling field, sibling element
        let expected = ["47", "35", "0", "2"];
        assert!(
            lines.windows(expected.len()).any(|window| window
                .iter()
                .map(String::as_str)
                .eq(expected.iter().copied())),
            "{route} the loop indexed field store must print {expected:?} in order:\n{text}"
        );
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly on the local toolchain"]
fn indexed_field_store_static_executes_on_both_routes() {
    // B1 D2=أ positive runtime witness (PREREGISTRATION_B1 §5): the
    // constant-index probe `indexed_field_store_static.sha` unrolls the same
    // three stores with proven const indices, so all 4 Form-2 stores are
    // validated ⇒ Accept, and the program compiles/links/runs with the SAME
    // semantic output 47/35/0/2 as the loop version. dblfree_violation=0.
    let _guard = RUNTIME_LOCK.lock().expect("runtime lock");
    for (route, args) in [
        ("Legacy", vec!["--dump-gate-report"]),
        ("Arena", vec!["--arena", "--dump-gate-report"]),
    ] {
        let output = run_local_runtime("probes/indexed_field_store_static.sha", &args);
        let text = combined(&output);
        assert!(
            output.status.success(),
            "{route} the static-index probe must compile, link, and run:\n{text}"
        );
        assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
        assert!(
            text.contains("form2 candidates=4 checked=4 validated=4"),
            "{route} all four const-index Form-2 stores must be validated:\n{text}"
        );
        assert!(text.contains("dblfree_violation=0"), "{text}");

        let lines: Vec<_> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect();
        // updated field, third element, sibling field, sibling element
        let expected = ["47", "35", "0", "2"];
        assert!(
            lines.windows(expected.len()).any(|window| window
                .iter()
                .map(String::as_str)
                .eq(expected.iter().copied())),
            "{route} static indexed field store must print {expected:?} in order:\n{text}"
        );
    }
}

#[test]
fn banking_programs_reconcile_all_bounded_shadow_store_sites() {
    for arena in [false, true] {
        for (file, expected) in [("banking_core.sha", 6), ("banking_v2.sha", 4)] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
            command
                .arg(repo_root().join("tests/srp01").join(file))
                .args([
                    "--stop-after",
                    "mir",
                    "--dump-projected-store-shadow",
                    "--dump-gate-report",
                ])
                .current_dir(repo_root());
            if arena {
                command.arg("--arena");
            }
            let output = command.output().expect("run banking shadow evidence");
            let text = combined(&output);
            assert!(output.status.success(), "arena={arena} file={file}: {text}");
            assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
            let census = text
                .lines()
                .find(|line| line.starts_with("[PROJECTED-STORE-SHADOW-CENSUS]"))
                .expect("shadow census");
            for key in ["facts", "validated", "derived_sites"] {
                assert_eq!(
                    stat_value(census, key),
                    Some(expected),
                    "{file} {key}: {census}"
                );
            }
            for key in ["unavailable", "orphan_sites", "orphan_facts"] {
                assert_eq!(stat_value(census, key), Some(0), "{file} {key}: {census}");
            }
        }
    }
}

#[test]
fn projected_store_shadow_does_not_pretend_compare_runs_ownership() {
    let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(repo_root().join("tests/srp01/probes/indexed_field_store.sha"))
        .args(["--compare", "--dump-projected-store-shadow"])
        .current_dir(repo_root())
        .output()
        .expect("run incompatible flags");
    let text = combined(&output);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("--dump-projected-store-shadow is not available with --compare"),
        "{text}"
    );
    assert!(!text.contains("[PROJECTED-STORE-SHADOW-CENSUS]"), "{text}");
}

// Adversarial review witnesses for the shadow reporter, not safety verdicts.
mod shadow_review {
    use shahin::mir::{
        Constant, Instruction, Location, MirFunction, Mutability, Operand, Place,
        ProjectedFieldStoreFact, Projection, Rvalue, Terminator, DROP_ID_UNASSIGNED,
    };
    use shahin::ownership_gate::projected_store_shadow_report;
    use shahin::type_id::make_compiler_type_id;

    fn place(local: usize) -> Place {
        Place::Local {
            local,
            projection: vec![],
        }
    }
    fn copy(local: usize) -> Operand {
        Operand::Copy(make_compiler_type_id(0), place(local))
    }
    fn int(value: i64) -> Operand {
        Operand::Constant(make_compiler_type_id(0), Constant::Int(value))
    }
    fn producer(
        symbol: &str,
        array: Operand,
        index: Operand,
        handle: usize,
        target: usize,
    ) -> Terminator {
        Terminator::Call {
            func: Operand::Constant(make_compiler_type_id(0), Constant::String(symbol.into())),
            args: vec![array, index],
            destination: Some((place(handle), target)),
            target,
            unwind: target,
            return_type: Some(make_compiler_type_id(0)),
        }
    }
    fn fixture() -> MirFunction {
        let mut mir = MirFunction::new();
        for _ in 0..5 {
            mir.add_local(make_compiler_type_id(0), Mutability::Mutable, None);
        }
        for _ in 0..3 {
            mir.add_block();
        }
        mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), int(0), 2, 1);
        mir.blocks[1].terminator = Terminator::Goto(2);
        mir.blocks[2].instructions.push(Instruction::Assign(
            Place::Local {
                local: 2,
                projection: vec![Projection::Field(0)],
            },
            Rvalue::Use(make_compiler_type_id(0), int(1)),
        ));
        mir.blocks[2].terminator = Terminator::Return { value: None };
        mir.projected_field_store_facts
            .push(ProjectedFieldStoreFact {
                producer_symbol: "shahin_array_element_box".into(),
                container: copy(0),
                container_is_addressable: true,
                index: int(0),
                handle_local: 2,
                producer_block: 0,
                location: Location {
                    block: 2,
                    statement: 0,
                },
                field_path: vec![Projection::Field(0)],
                chain_note: None,
            });
        mir
    }
    fn unavailable(mir: MirFunction, reason: &str) {
        let text = projected_store_shadow_report(&[mir]);
        assert!(text.contains("facts=1 validated=0 unavailable=1"), "{text}");
        assert!(text.contains(&format!("reason={reason}")), "{text}");
    }
    #[test]
    fn review_control_and_fresh_producer_per_iteration_validate() {
        let mut mir = fixture();
        assert!(projected_store_shadow_report(&[mir.clone()])
            .contains("facts=1 validated=1 unavailable=0"));
        mir.blocks[2].terminator = Terminator::Goto(0);
        assert!(projected_store_shadow_report(&[mir]).contains("facts=1 validated=1 unavailable=0"));
    }
    #[test]
    fn store_loop_cannot_reuse_a_handle_after_container_drop() {
        let mut mir = fixture();
        mir.blocks[2]
            .instructions
            .push(Instruction::Drop(place(0), DROP_ID_UNASSIGNED));
        mir.blocks[2].terminator = Terminator::Goto(2);
        unavailable(mir, "loop-carried-store-outside-slice");
    }
    #[test]
    fn nested_container_cannot_forge_addressability() {
        let mut mir = fixture();
        mir.blocks[0].terminator = producer("shahin_array_element_handle", copy(0), int(0), 3, 1);
        mir.blocks[1].terminator = producer("shahin_array_element_box", copy(3), int(0), 2, 2);
        mir.projected_field_store_facts[0].container = copy(3);
        mir.projected_field_store_facts[0].producer_block = 1;
        unavailable(mir, "nested-container-outside-slice");
    }
    #[test]
    fn projected_index_cannot_hide_a_redefined_dependency() {
        let mut mir = fixture();
        let index = Operand::Copy(
            make_compiler_type_id(0),
            Place::Local {
                local: 4,
                projection: vec![Projection::Index(1)],
            },
        );
        mir.blocks[0].terminator =
            producer("shahin_array_element_box", copy(0), index.clone(), 2, 1);
        mir.projected_field_store_facts[0].index = index;
        mir.blocks[1].instructions.push(Instruction::Assign(
            place(1),
            Rvalue::Use(make_compiler_type_id(0), int(1)),
        ));
        unavailable(mir, "index-outside-slice");
    }
    #[test]
    fn switch_cannot_move_the_handle_before_the_store() {
        let mut mir = fixture();
        mir.blocks[1].terminator = Terminator::SwitchInt {
            discr: Operand::Move(make_compiler_type_id(0), place(2)),
            targets: vec![(0, 2)],
            otherwise: 2,
        };
        unavailable(mir, "switch-use-outside-slice");
    }

    fn validated(mir: &MirFunction) {
        let text = projected_store_shadow_report(std::slice::from_ref(mir));
        assert!(
            text.contains(
                "facts=1 validated=1 unavailable=0 derived_sites=1 orphan_sites=0 orphan_facts=0"
            ),
            "{text}"
        );
    }

    #[test]
    fn dynamic_index_and_arena_path_controls_validate() {
        let mut mir = fixture();
        mir.projected_field_store_facts[0].index = copy(1);
        mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), copy(1), 2, 1);
        validated(&mir);
        let path = vec![Projection::Deref, Projection::Field(0)];
        mir.projected_field_store_facts[0].field_path = path.clone();
        if let Instruction::Assign(destination, _) = &mut mir.blocks[2].instructions[0] {
            *destination = Place::Local {
                local: 2,
                projection: path,
            };
        }
        validated(&mir);
        // A modeled value read, not element_box, may intervene.
        mir.blocks[1].terminator = producer("shahin_array_get", copy(0), copy(1), 3, 2);
        validated(&mir);
    }

    #[test]
    fn shipping_identity_survives_producer_and_store_relocation() {
        let mut mir = fixture();
        let new_producer = mir.add_block();
        let new_store = mir.add_block();
        mir.blocks[new_producer].terminator = mir.blocks[0].terminator.clone();
        mir.blocks[0].terminator = Terminator::Goto(new_producer);
        mir.blocks[new_store].instructions = std::mem::take(&mut mir.blocks[2].instructions);
        mir.blocks[new_store]
            .instructions
            .insert(0, Instruction::StorageLive(4));
        mir.blocks[new_store].terminator = Terminator::Return { value: None };
        mir.blocks[2].terminator = Terminator::Goto(new_store);
        // Deliberately stale, even out-of-range breadcrumbs are not authority.
        mir.projected_field_store_facts[0].producer_block = usize::MAX;
        mir.projected_field_store_facts[0].location = Location {
            block: usize::MAX,
            statement: usize::MAX,
        };
        validated(&mir);
        let text = projected_store_shadow_report(&[mir]);
        assert!(
            text.contains(&format!("block={new_store} statement=1")),
            "{text}"
        );
    }

    #[test]
    fn producer_identity_corruption_never_validates() {
        for (case, reason) in [
            (0, "producer-missing"),
            (1, "producer-ambiguous"),
            (2, "producer-symbol-mismatch"),
            (3, "producer-container-mismatch"),
            (4, "producer-index-mismatch"),
            (5, "producer-destination-mismatch"),
            (6, "producer-edges-outside-slice"),
            (7, "producer-arity-mismatch"),
            (8, "producer-not-call"),
            (9, "producer-missing"),
        ] {
            let mut mir = fixture();
            match case {
                0 => mir.blocks[0].terminator = Terminator::Goto(1),
                1 => {
                    mir.blocks[1].terminator =
                        producer("shahin_array_element_box", copy(0), int(0), 2, 2)
                }
                2 => mir.projected_field_store_facts[0].producer_symbol = "wrong_symbol".into(),
                3 => mir.projected_field_store_facts[0].container = copy(4),
                4 => mir.projected_field_store_facts[0].index = int(7),
                5 => {
                    if let Terminator::Call { destination, .. } = &mut mir.blocks[0].terminator {
                        *destination = Some((
                            Place::Local {
                                local: 2,
                                projection: vec![Projection::Deref],
                            },
                            1,
                        ));
                    }
                }
                6 => {
                    if let Terminator::Call { unwind, .. } = &mut mir.blocks[0].terminator {
                        *unwind = 2;
                    }
                }
                7 => {
                    if let Terminator::Call { args, .. } = &mut mir.blocks[0].terminator {
                        args.pop();
                    }
                }
                8 => {
                    if let Terminator::Call { func, .. } = &mut mir.blocks[0].terminator {
                        *func = copy(4);
                    }
                }
                9 => {
                    if let Terminator::Call { destination, .. } = &mut mir.blocks[0].terminator {
                        *destination = None;
                    }
                }
                _ => unreachable!(),
            }
            unavailable(mir, reason);
        }
    }

    #[test]
    fn unsupported_producer_cannot_be_made_valid_by_matching_its_record() {
        for symbol in ["shahin_array_get", "shahin_array_element_handle"] {
            let mut mir = fixture();
            mir.projected_field_store_facts[0].producer_symbol = symbol.into();
            mir.blocks[0].terminator = producer(symbol, copy(0), int(0), 2, 1);
            unavailable(mir, "producer-kind-outside-slice");
        }
    }

    #[test]
    fn store_identity_corruption_is_unavailable_and_exposes_orphans() {
        for case in 0..5 {
            let mut mir = fixture();
            let reason = match case {
                0 => {
                    mir.blocks[2].instructions.clear();
                    "store-not-found"
                }
                1 => {
                    let duplicate = mir.blocks[2].instructions[0].clone();
                    mir.blocks[2].instructions.push(duplicate);
                    "store-ambiguous"
                }
                2 => {
                    mir.projected_field_store_facts[0].handle_local = 4;
                    "store-not-found"
                }
                3 => {
                    mir.projected_field_store_facts[0].field_path = vec![Projection::Field(1)];
                    "store-not-found"
                }
                4 => {
                    mir.projected_field_store_facts[0].field_path =
                        vec![Projection::Index(1), Projection::Field(0)];
                    "field-path-outside-slice"
                }
                _ => unreachable!(),
            };
            let text = projected_store_shadow_report(std::slice::from_ref(&mir));
            let orphan_sites = if case == 0 {
                0
            } else if case == 1 {
                2
            } else {
                1
            };
            assert!(
                text.contains(&format!("orphan_sites={orphan_sites} orphan_facts=1")),
                "{text}"
            );
            assert!(text.contains("anchor=lowering-only"), "{text}");
            unavailable(mir, reason);
        }
    }

    #[test]
    fn duplicate_and_deleted_records_cannot_hide_missing_evidence() {
        let mut mir = fixture();
        mir.projected_field_store_facts
            .push(mir.projected_field_store_facts[0].clone());
        let text = projected_store_shadow_report(std::slice::from_ref(&mir));
        assert!(
            text.contains(
                "facts=2 validated=0 unavailable=2 derived_sites=1 orphan_sites=0 orphan_facts=0"
            ),
            "{text}"
        );
        assert_eq!(
            text.matches("reason=duplicate-store-record").count(),
            2,
            "{text}"
        );
        mir.projected_field_store_facts.clear();
        let text = projected_store_shadow_report(&[mir]);
        assert!(
            text.contains(
                "facts=0 validated=0 unavailable=0 derived_sites=1 orphan_sites=1 orphan_facts=0"
            ),
            "{text}"
        );
        assert!(text.contains("reason=derived-without-record"), "{text}");
    }

    #[test]
    fn independent_inventory_tracks_copy_move_cast_and_borrow_aliases() {
        use shahin::mir::BorrowKind;
        for value in [
            Rvalue::Use(make_compiler_type_id(0), copy(2)),
            Rvalue::Use(
                make_compiler_type_id(0),
                Operand::Move(make_compiler_type_id(0), place(2)),
            ),
            Rvalue::Cast(make_compiler_type_id(0), copy(2), make_compiler_type_id(0)),
            Rvalue::Borrow(make_compiler_type_id(0), BorrowKind::Shared, place(2)),
        ] {
            let mut mir = fixture();
            mir.projected_field_store_facts.clear();
            mir.blocks[1]
                .instructions
                .push(Instruction::Assign(place(3), value));
            if let Instruction::Assign(destination, _) = &mut mir.blocks[2].instructions[0] {
                *destination = Place::Local {
                    local: 3,
                    projection: vec![Projection::Field(0)],
                };
            }
            let text = projected_store_shadow_report(&[mir]);
            assert!(text.contains("facts=0 validated=0 unavailable=0 derived_sites=1 orphan_sites=1 orphan_facts=0"), "{text}");
        }
    }

    #[test]
    fn handle_and_container_aliases_and_final_rhs_uses_are_unavailable() {
        use shahin::mir::BorrowKind;
        for local in [0, 2] {
            for value in [
                Rvalue::Use(make_compiler_type_id(0), copy(local)),
                Rvalue::Use(
                    make_compiler_type_id(0),
                    Operand::Move(make_compiler_type_id(0), place(local)),
                ),
                Rvalue::Borrow(make_compiler_type_id(0), BorrowKind::Shared, place(local)),
                Rvalue::Borrow(make_compiler_type_id(0), BorrowKind::Mutable, place(local)),
                Rvalue::FieldAccess {
                    result_ty: make_compiler_type_id(0),
                    object: copy(local),
                    field: "missing".into(),
                    struct_type: "no_layout".into(),
                },
            ] {
                let mut mir = fixture();
                mir.blocks[1]
                    .instructions
                    .push(Instruction::Assign(place(3), value));
                unavailable(
                    mir,
                    if local == 0 {
                        "container-alias-outside-slice"
                    } else {
                        "handle-use-outside-slice"
                    },
                );
            }
        }
        let mut mir = fixture();
        if let Instruction::Assign(_, value) = &mut mir.blocks[2].instructions[0] {
            *value = Rvalue::Use(make_compiler_type_id(0), copy(2));
        }
        unavailable(mir, "handle-use-outside-slice");
    }

    #[test]
    fn redefinitions_storage_lifetimes_and_drops_break_the_identity_window() {
        for (local, reason) in [
            (0, "container-written-in-window"),
            (1, "index-written-in-window"),
            (2, "handle-written-in-window"),
        ] {
            for instruction in [
                Instruction::Assign(place(local), Rvalue::Use(make_compiler_type_id(0), int(9))),
                Instruction::StorageDead(local),
                Instruction::StorageLive(local),
            ] {
                let mut mir = fixture();
                mir.projected_field_store_facts[0].index = copy(1);
                mir.blocks[0].terminator =
                    producer("shahin_array_element_box", copy(0), copy(1), 2, 1);
                mir.blocks[1].instructions.push(instruction);
                unavailable(mir, reason);
            }
        }
        for local in [0, 2] {
            let mut mir = fixture();
            mir.blocks[1]
                .instructions
                .push(Instruction::Drop(place(local), DROP_ID_UNASSIGNED));
            unavailable(mir, "drop-in-window");
        }
        let mut mir = fixture();
        mir.blocks[1].instructions.push(Instruction::Assign(
            Place::Local {
                local: 4,
                projection: vec![Projection::Deref],
            },
            Rvalue::Use(make_compiler_type_id(0), int(9)),
        ));
        unavailable(mir, "projected-write-in-window");
    }

    #[test]
    fn unknown_calls_and_structural_mutators_are_not_assumed_pure() {
        for symbol in [
            "unknown_external",
            "shahin_array_element_box",
            "shahin_array_set",
        ] {
            let mut mir = fixture();
            mir.blocks[1].terminator = producer(symbol, copy(0), int(0), 3, 2);
            let reason = if matches!(symbol, "unknown_external" | "shahin_array_element_box") {
                "unmodeled-call-in-window"
            } else {
                "container-mutated-in-window"
            };
            unavailable(mir, reason);
        }
        // B3F (#68 full, D19/D20, restated pin declared in
        // PREREGISTRATION_B3F_ADDENDUM): a canonical `push`/`grow` on the exact
        // container place does not invalidate a boxed element handle, because
        // the handle is the separately allocated box, not an address inside the
        // slot buffer. The negative shapes stay covered by b3_04/b3_05
        // (non-canonical arity) and b3f_06/b3f_07 (other place / move).
        for symbol in ["shahin_array_push", "shahin_array_grow"] {
            let mut mir = fixture();
            mir.blocks[1].terminator = producer(symbol, copy(0), int(0), 3, 2);
            let text = projected_store_shadow_report(&[mir]);
            assert!(
                text.contains("facts=1 validated=1 unavailable=0"),
                "B3F {symbol}: a proven-stable growth must validate: {text}"
            );
        }
        // B3 (#68, D10): a free of the EXACT container place is no longer an
        // anonymous structural effect. The shadow still has no verdict, so it
        // records the item as unavailable — but with the proven-free reason.
        // The Reject itself is asserted on the authority in
        // tests/b3_form3_effect_controls.rs.
        let mut mir = fixture();
        mir.blocks[1].terminator = producer("shahin_array_free", copy(0), int(0), 3, 2);
        unavailable(mir, "container-freed-before-store:1");
        let mut mir = fixture();
        mir.blocks[1].terminator = producer("shahin_array_get", copy(2), int(0), 3, 2);
        unavailable(mir, "unmodeled-call-in-window");
        let mut mir = fixture();
        mir.blocks[1].terminator = producer(
            "shahin_array_get",
            Operand::Move(make_compiler_type_id(0), place(0)),
            int(0),
            3,
            2,
        );
        unavailable(mir, "unmodeled-call-in-window");
        let mut mir = fixture();
        mir.projected_field_store_facts[0].index = copy(1);
        mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), copy(1), 2, 1);
        mir.blocks[1].terminator = producer("shahin_array_get", copy(0), int(0), 1, 2);
        unavailable(mir, "identity-written-in-window");
        // Redefining the container with an accessor result is caught even
        // earlier by the independent (flow-insensitive) nested inventory.
        let mut mir = fixture();
        mir.blocks[1].terminator = producer("shahin_array_get", copy(0), int(0), 0, 2);
        unavailable(mir, "nested-container-outside-slice");
    }

    #[test]
    fn joins_loops_and_unreachable_stores_are_not_identity_proofs() {
        let mut mir = fixture();
        let producer_block = mir.add_block();
        mir.blocks[producer_block].terminator = mir.blocks[0].terminator.clone();
        mir.blocks[0].terminator = Terminator::SwitchInt {
            discr: copy(4),
            targets: vec![(0, producer_block)],
            otherwise: 1,
        };
        unavailable(mir, "producer-not-dominating");
        let mut mir = fixture();
        mir.blocks[1].terminator = Terminator::SwitchInt {
            discr: copy(4),
            targets: vec![(0, 1)],
            otherwise: 2,
        };
        unavailable(mir, "loop-in-window");
        let mut mir = fixture();
        mir.blocks[1].terminator = Terminator::Return { value: None };
        unavailable(mir, "store-block-unreachable");
    }

    #[test]
    fn unsupported_addressability_and_chain_notes_stay_unavailable() {
        let mut mir = fixture();
        mir.projected_field_store_facts[0].container_is_addressable = false;
        unavailable(mir, "container-not-addressable");
        let mut mir = fixture();
        mir.projected_field_store_facts[0].container = int(0);
        unavailable(mir, "container-not-addressable");
        let mut mir = fixture();
        mir.projected_field_store_facts[0].chain_note =
            Some("deref-folded-into-element-destination".into());
        unavailable(mir, "chain-note:deref-folded-into-element-destination");
    }

    #[test]
    fn dynamic_index_move_and_drop_are_unavailable_but_copy_is_allowed() {
        for instruction in [
            Instruction::Assign(
                place(3),
                Rvalue::Use(
                    make_compiler_type_id(0),
                    Operand::Move(make_compiler_type_id(0), place(1)),
                ),
            ),
            Instruction::Drop(place(1), DROP_ID_UNASSIGNED),
        ] {
            let mut mir = fixture();
            mir.projected_field_store_facts[0].index = copy(1);
            mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), copy(1), 2, 1);
            mir.blocks[1].instructions.push(instruction);
            unavailable(mir, "index-consumed-in-window");
        }
        let mut mir = fixture();
        mir.projected_field_store_facts[0].index = copy(1);
        mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), copy(1), 2, 1);
        mir.blocks[1].instructions.push(Instruction::Assign(
            place(3),
            Rvalue::Use(make_compiler_type_id(0), copy(1)),
        ));
        validated(&mir);
    }

    #[test]
    fn projected_extraction_cannot_launder_nested_container_provenance() {
        use shahin::mir::BorrowKind;
        let extracted = Place::Local {
            local: 3,
            projection: vec![Projection::Deref, Projection::Field(0)],
        };
        for value in [
            Rvalue::Use(
                make_compiler_type_id(0),
                Operand::Copy(make_compiler_type_id(0), extracted.clone()),
            ),
            Rvalue::Use(
                make_compiler_type_id(0),
                Operand::Move(make_compiler_type_id(0), extracted.clone()),
            ),
            Rvalue::Cast(
                make_compiler_type_id(0),
                Operand::Copy(make_compiler_type_id(0), extracted.clone()),
                make_compiler_type_id(0),
            ),
            Rvalue::Borrow(
                make_compiler_type_id(0),
                BorrowKind::Shared,
                extracted.clone(),
            ),
            Rvalue::FieldAccess {
                result_ty: make_compiler_type_id(0),
                object: copy(3),
                field: "array".into(),
                struct_type: "no_layout".into(),
            },
            Rvalue::Dereference(make_compiler_type_id(0), extracted.clone()),
        ] {
            let mut mir = fixture();
            mir.blocks[0].terminator = producer("shahin_array_element_box", copy(0), int(0), 3, 1);
            mir.blocks[1]
                .instructions
                .push(Instruction::Assign(place(4), value));
            mir.blocks[1].terminator = producer("shahin_array_element_box", copy(4), int(0), 2, 2);
            mir.projected_field_store_facts[0].container = copy(4);
            mir.projected_field_store_facts[0].producer_block = 1;
            unavailable(mir, "nested-container-outside-slice");
        }
    }

    #[test]
    fn report_is_deterministic_read_only_and_empty_is_only_a_bounded_census() {
        let mut mir = fixture();
        mir.blocks[1].instructions.push(Instruction::StorageDead(2));
        let before = format!("{mir:?}");
        let report = projected_store_shadow_report(std::slice::from_ref(&mir));
        for _ in 0..16 {
            assert_eq!(
                report,
                projected_store_shadow_report(std::slice::from_ref(&mir))
            );
        }
        assert_eq!(before, format!("{mir:?}"));
        assert_eq!(projected_store_shadow_report(&[]),
            "[PROJECTED-STORE-SHADOW-CENSUS] functions=0 facts=0 validated=0 unavailable=0 derived_sites=0 orphan_sites=0 orphan_facts=0 scope=bounded-identity-only\n");
    }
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
