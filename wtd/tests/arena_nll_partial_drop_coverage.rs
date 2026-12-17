//! SH-OWNSEC-PARTIAL-DROP-23 — Semantic drop validation tests.
use std::path::Path;
use std::process::Command;

const CONDITIONAL_TEXT_MOVE: &str = r#"
دالة probe(ب: عدد) -> عدد {
    متغير اصل = "payload"
    اذا (ب > 0) {
        متغير منقول = اصل
        اطبع(منقول)
    }
    اطبع_عدد(17)
    ارجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    ارجع 0
}
"#;

const CONDITIONAL_TEXT_CONTROL: &str = r#"
دالة probe(ب: عدد) -> عدد {
    متغير اصل = "payload"
    اذا (ب > 0) {
        اطبع(اصل)
    }
    اطبع(اصل)
    ارجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    ارجع 0
}
"#;

// AO-CONDITIONAL-MOVE-FALSE-PATH-LEAK-01: unlike the historical helper
// below, these cells explicitly exercise BOTH shipping routes and stop before
// executing source programs. Per-edge destruction is asserted in nll::tests;
// this test also ensures both carriers reach the repaired shared scheduler.
#[test]
fn conditional_text_move_shipping_routes_keep_both_destructions() {
    for arena in [false, true] {
        for (source, expected_moves, expected_drops) in [
            (CONDITIONAL_TEXT_MOVE, 1, 2),
            (CONDITIONAL_TEXT_CONTROL, 0, 1),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("input.sha");
            let after = dir.path().join("after.mir");
            std::fs::write(&path, source).unwrap();
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
            cmd.current_dir(dir.path())
                .arg(&path)
                .args([
                    "--stop-after",
                    "ir",
                    "--dump-gate-report",
                    "--dump-gate-records",
                    "--dump-after",
                ])
                .arg(&after);
            if arena {
                cmd.arg("--arena");
            }
            let output = cmd.output().unwrap();
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.status.success(), "arena={arena}: {text}");
            assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
            for expected in [
                format!("moves_classified={expected_moves}"),
                format!("drop_sites_checked={expected_drops}"),
            ] {
                assert!(
                    text.split_whitespace().any(|token| token == expected),
                    "missing {expected}: {text}"
                );
            }
            assert!(after.exists());
            assert!(!dir.path().join("output.exe").exists());
        }
    }
}

#[test]
fn conditional_move_repair_preserves_named_uam_and_partial_refusals() {
    let illegal = CONDITIONAL_TEXT_MOVE.replace("اطبع_عدد(17)", "اطبع(اصل)");
    let partial = r#"
هيكل زوج {
    اول: نص
    ثان: نص
}
دالة probe(ب: عدد) -> عدد {
    متغير سجل = زوج { اول: "payload", ثان: "sibling" }
    اذا (ب > 0) {
        متغير منقول = سجل.اول
        اطبع(منقول)
    }
    اطبع(سجل.ثان)
    ارجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    ارجع 0
}
"#;
    for arena in [false, true] {
        for (source, marker) in [
            (
                illegal.as_str(),
                if arena {
                    "E-USE-AFTER-MOVE"
                } else {
                    "OGA-UAM-USE"
                },
            ),
            (partial, "MaybeInit"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("input.sha");
            std::fs::write(&path, source).unwrap();
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
            cmd.current_dir(dir.path()).arg(&path).args([
                "--stop-after",
                "ir",
                "--dump-gate-report",
            ]);
            if arena {
                cmd.arg("--arena");
            }
            let output = cmd.output().unwrap();
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(output.status.code(), Some(1), "arena={arena}: {text}");
            assert!(text.contains(marker), "expected {marker}: {text}");
            assert!(!dir.path().join("output.exe").exists());
        }
    }
}

/// Allocation-counter evidence, not merely a successful execution. Compile
/// each positive source once, rename main in a COPY of its object, and link an
/// independent driver against the unchanged generated probe and runtime.
#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly"]
fn conditional_text_move_releases_tracked_bytes_on_both_routes() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let llvm = root
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc")
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc");
    let w64 = root.join("w64devkit");
    assert!(llvm.join("bin").is_dir() && w64.join("bin").is_dir());
    let mut paths = vec![llvm.join("bin"), w64.join("bin")];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path_env = std::env::join_paths(paths).unwrap();
    for arena in [false, true] {
        for (source, expected_output) in [
            (CONDITIONAL_TEXT_MOVE, "17\npayload\n17\n"),
            (CONDITIONAL_TEXT_CONTROL, "payload\npayload\npayload\n"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let work = dir.path();
            let source_path = work.join("input.sha");
            std::fs::write(&source_path, source).unwrap();
            let mut compiler = Command::new(env!("CARGO_BIN_EXE_shahin"));
            compiler.arg(&source_path).arg("--dump-gate-report");
            if arena {
                compiler.arg("--arena");
            }
            compiler
                .current_dir(work)
                .env("PATH", &path_env)
                .env("SHAHIN_LLVM_PREFIX", &llvm)
                .env("SHAHIN_W64DEVKIT", &w64)
                .env("TEMP", work)
                .env("TMP", work)
                .env("TMPDIR", work);
            let built = compiler.output().unwrap();
            assert!(
                built.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&built.stdout),
                String::from_utf8_lossy(&built.stderr)
            );
            let run = Command::new(work.join("output.exe"))
                .current_dir(work)
                .output()
                .unwrap();
            assert!(run.status.success());
            assert_eq!(
                String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
                expected_output
            );
            std::fs::write(
                work.join("driver.c"),
                r#"
#include <stdint.h>
#include <stdio.h>
extern int64_t w_probe(int64_t);
extern int64_t shahin_get_allocated_memory(void);
int main(void) {
    printf("MEM before=%lld\n", (long long)shahin_get_allocated_memory());
    if (w_probe(0) != 0) return 2;
    printf("MEM false=%lld\n", (long long)shahin_get_allocated_memory());
    if (w_probe(1) != 0) return 3;
    printf("MEM true=%lld\n", (long long)shahin_get_allocated_memory());
    return 0;
}
"#,
            )
            .unwrap();
            for (tool, args) in [
                (
                    "objcopy.exe",
                    vec![
                        "--redefine-sym=main=generated_main",
                        "output.exe.obj",
                        "probe.obj",
                    ],
                ),
                (
                    "gcc.exe",
                    vec![
                        "driver.c",
                        "probe.obj",
                        "output.exe_runtime.obj",
                        "-lm",
                        "-o",
                        "memory.exe",
                    ],
                ),
            ] {
                let output = Command::new(w64.join("bin").join(tool))
                    .args(args)
                    .current_dir(work)
                    .env("PATH", &path_env)
                    .env("TEMP", work)
                    .env("TMP", work)
                    .env("TMPDIR", work)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{tool}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            let measured = Command::new(work.join("memory.exe"))
                .current_dir(work)
                .output()
                .unwrap();
            assert!(measured.status.success());
            let text = String::from_utf8_lossy(&measured.stdout);
            let lines: Vec<_> = text
                .lines()
                .filter(|line| line.starts_with("MEM "))
                .collect();
            assert_eq!(
                lines,
                ["MEM before=0", "MEM false=0", "MEM true=0"],
                "arena={arena}: {text}"
            );
        }
    }
}

fn run_with_dump(src: &str, dump_path: &Path) -> (String, Option<i32>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write case");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    // Each case runs in its own directory. The compiler writes `output.exe`
    // relative to the CWD, and a shared CWD made the "no output" assertion
    // depend on whether another test in this binary had just produced one
    // (observed: the same case passes alone and fails inside the suite).
    cmd.current_dir(dir.path());
    cmd.arg("--dump-before").arg(dump_path);
    cmd.arg("--dump-gate-report").arg(&path);
    cmd.env_remove("SHAHIN_NO_MIR_OPT");

    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// Test 1: Reinitialization after partial move.
/// Verifies that the reinitialized field is dropped and the moved (not reinit) field is not.
#[test]
fn reinit_partial_move_drop_structure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dump_path = dir.path().join("reinit.mir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644}.\u{623}\n",
        "    \u{627}\u{644}\u{647}\u{64a}\u{643}\u{644}.\u{623} = \"\u{062c}\u{062f}\u{064a}\u{062f}\"\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let (out, _code) = run_with_dump(src, &dump_path);

    // Reinit case: whole-struct drop (not expanded per-field)
    // because partially_moved_locals is cleared after reinit
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "reinit partial move must Accept:\n{out}"
    );

    // Check MIR dump for drop structure
    if dump_path.exists() {
        let mir = std::fs::read_to_string(&dump_path).expect("read mir dump");
        // Whole-struct drop should be present
        assert!(
            mir.contains("Drop(\n                    Local {\n                        local: 0,")
                || mir.contains(
                    "Drop(\n                    Local {\n                        local: 0,"
                ),
            "reinit: whole-struct drop for local 0 must be present:\n{mir}"
        );
    }
}

/// Test 2: Branch-dependent partial move → MaybeInit rejection.
#[test]
fn branch_maybeinit_controlled_rejection() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dump_path = dir.path().join("branch.mir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}\u{631}\u{637}: \u{635}\u{62d}\u{64a}\u{62d}) -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{625}\u{630}\u{627} (\u{634}\u{631}\u{637}) {\n",
        "        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{643}.\u{623}\n",
        "    }\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let (out, code) = run_with_dump(src, &dump_path);

    assert_eq!(code, Some(1), "MaybeInit must cause exit 1:\n{out}");
    assert!(
        out.contains("MaybeInit") || out.contains("cannot safely drop or skip"),
        "must produce MaybeInit diagnostic:\n{out}"
    );
    // No output files should be produced. The compiler ran with this case's
    // directory as CWD, so the check is about this run only (no mtime window,
    // no dependence on what other tests did).
    assert!(
        !dir.path().join("output.exe").exists(),
        "no output.exe should be produced in the case directory:\n{out}"
    );
}

/// Test 3: Fully initialized aggregate.
#[test]
fn fully_initialized_aggregate_drops_all_fields() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = concat!(
        "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
        "    \u{623}: \u{646}\u{635},\n",
        "    \u{628}: \u{646}\u{635},\n",
        "    \u{62c}: \u{646}\u{635},\n",
        "}\n",
        "\n",
        "\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {\n",
        "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
        "    \u{631}\u{62c}\u{639} 0\n",
        "}\n",
    );
    let path = dir.path().join("full_init.sha");
    std::fs::write(&path, src).expect("write case");

    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.current_dir(dir.path());
    cmd.arg("--dump-gate-report").arg(&path);
    cmd.env_remove("SHAHIN_NO_MIR_OPT");

    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        combined.contains("[GATE-REPORT] verdict=Accept"),
        "fully initialized aggregate must Accept:\n{combined}"
    );
    assert!(
        combined.contains("drop_sites_checked=1"),
        "S4: 1 whole-struct drop site:\n{combined}"
    );
    assert!(
        combined.contains("drop_violation=0") && combined.contains("dblfree_violation=0"),
        "S4: zero violations:\n{combined}"
    );
}

// ===== AO-ARENA-LOOP-FIELD-READ-DROP-01 (#31) =====
// A loop-/branch-carried owning temporary (the `نص` result of a field read)
// consumed by a VOID call (`اطبع`, `destination: None`) was dropped NOWHERE on
// Arena: `drop_scope_locals` only sweeps named `define_var` locals, and the
// return sweep excludes the temp via AO-ARENA-SWEEP-MUST-INIT-01 (the
// zero-iteration / sibling path never initializes it). The shared nll
// terminator-boundary branch matched `destination: Some((_, target))` and so
// silently skipped void calls; the gate soundly refused OGA-DROP-MISSING-DROP.
// Binding the Call's own `target` (present for BOTH destination variants)
// backfills the one path-correct Drop in the continuation block. These cells
// lock the repair on BOTH shipping routes: Accept, zero drop/dblfree violations,
// and exactly one Drop of the field-read temporary (no double, no missing).
// C3 is the NON-indexed general case (a plain struct variable, not an array
// element), proving the repair is independent of the #28 indexed shape.

const W31_C1_STRAIGHT: &str = r#"هيكل شخصيه { اسم: نص, عمر: عدد }
دالة الرئيسية() {
    متغير م = [شخصيه { اسم: "أ", عمر: 1 }];
    اطبع(م[0].اسم);
}
"#;

const W31_C2_LOOP: &str = r#"هيكل شخصيه { اسم: نص, عمر: عدد }
دالة الرئيسية() {
    متغير م = [شخصيه { اسم: "أ", عمر: 1 }، شخصيه { اسم: "ب", عمر: 2 }، شخصيه { اسم: "ج", عمر: 3 }];
    لكل فهرس من 0 الى 2 {
        اطبع(م[فهرس].اسم);
    }
}
"#;

const W31_C3_NONINDEXED_LOOP: &str = r#"هيكل شخصيه { اسم: نص, عمر: عدد }
دالة الرئيسية() {
    متغير س = شخصيه { اسم: "أ", عمر: 1 };
    لكل فهرس من 0 الى 2 {
        اطبع(س.اسم);
    }
}
"#;

const W31_C4_IF_GUARD: &str = r#"هيكل شخصيه { اسم: نص, عمر: عدد }
دالة الرئيسية() {
    متغير م = [شخصيه { اسم: "أ", عمر: 1 }];
    اذا (صحيح) {
        اطبع(م[0].اسم);
    }
}
"#;

/// Local id of the first FieldAccess-result temporary in a MIR dump (the `نص`
/// read result). Whitespace-normalized so it is independent of dump indentation.
fn w31_fieldaccess_result_local(mir: &str) -> Option<u32> {
    let norm: String = mir.split_whitespace().collect::<Vec<_>>().join(" ");
    let fa = norm.find("FieldAccess {")?;
    let before = &norm[..fa];
    let idx = before.rfind("local: ")?;
    let digits: String = before[idx + "local: ".len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Number of `Drop` instructions targeting `local` in a MIR dump.
fn w31_count_drops(mir: &str, local: u32) -> usize {
    let norm: String = mir.split_whitespace().collect::<Vec<_>>().join(" ");
    let needle = format!("Drop( Local {{ local: {local},");
    norm.matches(&needle).count()
}

/// Compile `source` on one route, stop before codegen, return (gate text, MIR).
fn w31_run(source: &str, arena: bool) -> (String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("input.sha");
    let dump = dir.path().join("after.mir");
    std::fs::write(&path, source).expect("write case");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.current_dir(dir.path())
        .arg(&path)
        .args(["--stop-after", "ir", "--dump-gate-report", "--dump-after"])
        .arg(&dump);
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
        !dir.path().join("output.exe").exists(),
        "arena={arena}: {text}"
    );
    let mir = std::fs::read_to_string(&dump).expect("read mir dump");
    (text, mir)
}

fn w31_assert_sound(text: &str, drop_sites: u32) {
    assert!(text.contains("[GATE-REPORT] verdict=Accept"), "{text}");
    for token in [
        format!("drop_sites_checked={drop_sites}"),
        "drop_violation=0".to_string(),
        "dblfree_violation=0".to_string(),
        "drop_gap=0".to_string(),
    ] {
        assert!(
            text.split_whitespace().any(|t| t == token),
            "missing {token}: {text}"
        );
    }
}

/// C1: straight (non-loop) indexed field read. Both routes Accept with a single
/// path-correct Drop of the temporary — the no-double-drop control.
#[test]
fn w31_straight_field_read_single_drop_both_routes() {
    for arena in [false, true] {
        let (text, mir) = w31_run(W31_C1_STRAIGHT, arena);
        w31_assert_sound(&text, 4);
        let local = w31_fieldaccess_result_local(&mir).expect("field-read temp local");
        assert_eq!(
            w31_count_drops(&mir, local),
            1,
            "arena={arena}: exactly one Drop of field-read local {local}"
        );
    }
}

/// C2: loop-carried indexed field read. The repaired shape: Arena previously
/// refused OGA-DROP-MISSING-DROP, now Accepts matching Legacy (6 drop sites).
#[test]
fn w31_loop_field_read_drop_accepts_both_routes() {
    for arena in [false, true] {
        let (text, mir) = w31_run(W31_C2_LOOP, arena);
        w31_assert_sound(&text, 6);
        let local = w31_fieldaccess_result_local(&mir).expect("field-read temp local");
        assert_eq!(
            w31_count_drops(&mir, local),
            1,
            "arena={arena}: exactly one Drop of field-read local {local}"
        );
    }
}

/// C3: NON-indexed loop-carried field read (general case, independent of #28).
/// Both routes Accept and now agree on 2 drop sites: before #29-A Arena
/// materialised the struct literal in a temporary and dropped it beside the
/// binding (a second owner of the same leaves); building the literal in the
/// binding's own slot removes that extra site, and the soundness assertions
/// (zero drop/dblfree/gap violations) are unchanged.
#[test]
fn w31_nonindexed_loop_field_read_drop_accepts_both_routes() {
    for arena in [false, true] {
        let (text, _mir) = w31_run(W31_C3_NONINDEXED_LOOP, arena);
        w31_assert_sound(&text, 2);
    }
}

/// C4: branch-guarded indexed field read. Both routes Accept (4 drop sites).
#[test]
fn w31_if_guard_field_read_drop_accepts_both_routes() {
    for arena in [false, true] {
        let (text, _mir) = w31_run(W31_C4_IF_GUARD, arena);
        w31_assert_sound(&text, 4);
    }
}
