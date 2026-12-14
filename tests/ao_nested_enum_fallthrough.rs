// AO-LEGACY-MATCH-EXHAUSTIVE-FALLTHROUGH-01 (#179) / AO-NESTED-BUILTIN-ENUM-
// INSTANCE-01 (#181) / AO-ARENA-UNANNOTATED-RETURN-VOID-01 (#182).
//
// Measured before the repairs (2026-11-09, `A:\wtd\wtd\.temp\regress`):
//
// | witness              | legacy before                    | both routes after |
// | -------------------- | -------------------------------- | ----------------- |
// | nested_opt.sha       | rc=1, 2× E40001 «غير مُهيأ: ?»   | prints 3, rc=0    |
// | genret.sha           | (arena returned void signature)  | prints 8          |
// | voidfn.sha (control) | 7                                | 7 (unchanged)     |
//
// Roots:
//   #179: an exhaustive `طابق` over a closed builtin set still emitted
//         `Goto(merge_block)` after the last arm, so the maybe-uninit engines
//         saw a path that never writes the result temp and reported E40001.
//         The coverage proof MUST compare canonical discriminants
//         (`builtin_variant_discriminant`): the parser emits `لا_شئ` while
//         source may spell `لا_شيء`, and normalize_arabic_name does not unify
//         hamza — a string-equality proof is silently false (first failed
//         attempt: after-MIR byte-identical, 0 Unreachable).
//   #181: nested builtin instance spellings (`خيار<خيار<عدد>>`) were flattened
//         by naive `<`/`>` splitting; concrete_type_spelling now recurses and
//         the IR side splits type arguments at depth 0.
//   #182: the arena return-type precedence put the registry's default Void
//         signature ABOVE the inferred body value, so an unannotated function
//         returning a value got a void MIR signature. Order is now annotation
//         → inferred typevar → body value → registry last resort.
//
// Anti-weakening guard: a NON-exhaustive match whose result is used must still
// be rejected on legacy with E40001 (measured: rc=1, two E40001 reports). The
// fall-through repair only fires when exhaustiveness is proven.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Nested option: `بعض(بعض(3))` matched twice — the inner match result feeds
/// `اطبع` inside the outer arm. Before #179/#181 this was 2× E40001 on legacy.
const NESTED_OPT: &str = r#"دالة main() -> عدد {
  متغير س = بعض(بعض(3));
  طابق س { بعض(داخلي) => { طابق داخلي { بعض(ق) => { اطبع(ق) } لا_شيء => { اطبع(0) } } } لا_شيء => { اطبع(-2) } };
  ارجع 0
}
"#;

/// Unannotated function returning a value: the MIR signature must be i64, not
/// void, on BOTH routes (arena before #182 published the registry's Void).
const GENRET: &str = r#"دالة جمع(س, ص) {
    ارجع س + ص
}
اطبع_عدد(جمع(5, 3))
"#;

/// Control: unannotated function with NO value return stays Void on both
/// routes — the #182 repair must not turn every unannotated body into i64.
const VOIDFN: &str = r#"دالة نادِ(س) {
    اطبع_عدد(س)
}
دالة main() -> عدد {
    نادِ(7);
    ارجع 0
}
"#;

/// NON-exhaustive match whose result is used: legacy has no semantic
/// exhaustiveness check (pre-existing capability gap), so the maybe-uninit
/// E40001 is the load-bearing rejection and MUST survive the #179 repair.
const NONEXHAUST_USED: &str = r#"دالة main() -> عدد {
  متغير س = بعض(3);
  متغير ع = طابق س { بعض(ق) => { ق } };
  اطبع(ع);
  ارجع 0
}
"#;

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

fn compile(exe: &str, source: &Path, dir: &Path, arena: bool) -> (Option<i32>, String) {
    let mut cmd = Command::new(exe);
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), combined)
}

/// The compiler prints the program's own output between two `======` rules.
fn program_output(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    let mut seen_rule = false;
    for line in stdout.lines() {
        let line = line.trim_end_matches('\r');
        if line == "==================" {
            if seen_rule {
                inside = false;
            } else {
                seen_rule = true;
                inside = true;
            }
            continue;
        }
        if inside && !line.trim().is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn assert_prints(source: &str, expected: &[&str], arena: bool, label: &str) {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "fixture.sha", source);
    let (code, log) = compile(exe, &src, dir.path(), arena);
    let route = if arena { "arena" } else { "legacy" };
    assert_eq!(code, Some(0), "{label}: must compile on {route}\n{log}");
    assert!(
        !log.contains("errorE40001"),
        "{label}: no maybe-uninit report may remain on {route}\n{log}"
    );
    let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        program_output(&log),
        want,
        "{label}: wrong program output on {route}\n{log}"
    );
}

#[test]
fn nested_option_match_prints_the_inner_payload_on_both_routes() {
    for arena in [false, true] {
        assert_prints(NESTED_OPT, &["3"], arena, "nested option");
    }
}

#[test]
fn unannotated_value_return_is_not_void_on_both_routes() {
    for arena in [false, true] {
        assert_prints(GENRET, &["8"], arena, "unannotated value return");
    }
}

#[test]
fn unannotated_no_value_return_stays_void_on_both_routes() {
    for arena in [false, true] {
        assert_prints(VOIDFN, &["7"], arena, "void control");
    }
}

#[test]
fn non_exhaustive_used_match_is_still_rejected_on_legacy() {
    // Anti-weakening: the #179 Unreachable fall-through fires ONLY on proven
    // exhaustiveness. Here the closed set {بعض, لا_شيء} is not covered, the
    // Goto(merge) path survives, and E40001 must reject the used result.
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "fixture.sha", NONEXHAUST_USED);
    let (code, log) = compile(exe, &src, dir.path(), false);
    assert_ne!(
        code,
        Some(0),
        "non-exhaustive used match must not compile\n{log}"
    );
    assert!(
        log.contains("errorE40001"),
        "the maybe-uninit rejection (E40001) must survive the exhaustiveness \
         repair — silencing it would weaken the diagnostic\n{log}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a rejected program must leave no artifact"
    );
}

#[test]
fn non_exhaustive_match_is_semantically_rejected_on_arena() {
    // Arena DOES have the semantic exhaustiveness check (pre-existing): the
    // same program is rejected before lowering, naming the missing variant.
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "fixture.sha", NONEXHAUST_USED);
    let (code, log) = compile(exe, &src, dir.path(), true);
    assert_ne!(
        code,
        Some(0),
        "arena must reject non-exhaustive match\n{log}"
    );
    assert!(
        log.contains("غير شامل"),
        "arena rejection must name the exhaustiveness failure\n{log}"
    );
}
