//! P0-B \u{2014} runtime element lvalues.
//!
//! An indexed assignment target is no longer rejected (P0-A) nor silently lost.
//! The compiler now lowers it through runtime element handles:
//!
//! * `\u{645}[i].\u{62d}\u{642}\u{644} = \u{2026}`  \u{2192} `shahin_array_element_box` (first touch), then a field
//!   store through the box handle;
//! * `\u{645}[i][j] = \u{2026}`   \u{2192} `shahin_array_element_handle`, then `shahin_array_set`.
//!
//! These cells run the real binary so a wrong address shows up as corrupted
//! output or a heap-corruption exit (`0xc0000374`), not as a passing MIR shape.
//! Every cell also asserts the exact printed values, because the pre-P0-B
//! pipeline printed stale data without any diagnostic.
//!
//! Arabic Script is embedded as `\u{...}` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

// The compiler writes its executable and intermediate LLVM file to shared
// workspace paths, so these runtime cells must not compile concurrently.
static CODEGEN_RUN_LOCK: Mutex<()> = Mutex::new(());

/// `\u{645}[0].\u{627}\u{633}\u{645} = "\u{628}"` stores into a field of a struct element. The pre-P0-B
/// pipeline wrote through an uninitialised pointer temporary.
const FIELD_THROUGH_ELEMENT: &str = "\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635}, \u{639}\u{645}\u{631}: \u{639}\u{62f}\u{62f} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\", \u{639}\u{645}\u{631}: 7 }];\n    \u{645}[0].\u{627}\u{633}\u{645} = \"\u{628}\";\n    \u{645}[0].\u{639}\u{645}\u{631} = 9;\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{627}\u{633}\u{645});\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{645}[0].\u{639}\u{645}\u{631});\n}\n";

/// Arena must store through the indexed element handle, not a copied struct.
const ARENA_SCALAR_FIELD_WRITE: &str = "\u{647}\u{64a}\u{643}\u{644} \u{62d}\u{633}\u{627}\u{628} { \u{631}\u{635}\u{64a}\u{62f}: \u{639}\u{62f}\u{62f}, \u{639}\u{644}\u{627}\u{645}\u{629}: \u{639}\u{62f}\u{62f} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{62d}\u{633}\u{627}\u{628}\u{627}\u{62a} = [\u{62d}\u{633}\u{627}\u{628} { \u{631}\u{635}\u{64a}\u{62f}: 7, \u{639}\u{644}\u{627}\u{645}\u{629}: 7 }, \u{62d}\u{633}\u{627}\u{628} { \u{631}\u{635}\u{64a}\u{62f}: 2, \u{639}\u{644}\u{627}\u{645}\u{629}: 3 }];\n    \u{62d}\u{633}\u{627}\u{628}\u{627}\u{62a}[0].\u{631}\u{635}\u{64a}\u{62f} = 42;\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{62d}\u{633}\u{627}\u{628}\u{627}\u{62a}[0].\u{631}\u{635}\u{64a}\u{62f});\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{62d}\u{633}\u{627}\u{628}\u{627}\u{62a}[0].\u{639}\u{644}\u{627}\u{645}\u{629});\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{62d}\u{633}\u{627}\u{628}\u{627}\u{62a}[1].\u{631}\u{635}\u{64a}\u{62f});\n}\n";

/// `\u{645}[0][0] = "\u{628}"` addresses an element inside a nested array.
const NESTED_ELEMENT: &str = "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}: \u{645}\u{635}\u{641}\u{648}\u{641}\u{629}<\u{645}\u{635}\u{641}\u{648}\u{641}\u{629}<\u{646}\u{635}>> = [[\"\u{623}\"], [\"\u{62c}\"]];\n    \u{645}[0][0] = \"\u{628}\";\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0][0]);\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[1][0]);\n}\n";

/// The slot is stored twice: from a binding, then from a literal. The store
/// consumes the binding (the container owns the element), so the program never
/// reads `\u{633}` afterwards. The replaced string must be released, the final read
/// must observe the literal, and the sibling field must be untouched.
const FIELD_OVERWRITE_FROM_PLACE_THEN_LITERAL: &str = "\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635}, \u{639}\u{645}\u{631}: \u{639}\u{62f}\u{62f} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\", \u{639}\u{645}\u{631}: 7 }];\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{62a}\";\n    \u{645}[0].\u{627}\u{633}\u{645} = \u{633};\n    \u{645}[0].\u{627}\u{633}\u{645} = \"\u{62f}\";\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{627}\u{633}\u{645});\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{645}[0].\u{639}\u{645}\u{631});\n}\n";

/// The element field store takes ownership of a string binding. Reading the
/// binding afterwards is a use-after-move, exactly as for a field of a local
/// struct, so it must be rejected rather than silently aliased.
const FIELD_STORE_CONSUMES_BINDING: &str = "\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\" }];\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{62a}\";\n    \u{645}[0].\u{627}\u{633}\u{645} = \u{633};\n    \u{627}\u{637}\u{628}\u{639}(\u{633});\n}\n";

/// `\u{633}[0].\u{639}\u{646}\u{627}\u{635}\u{631}[0] = "\u{628}"` crosses a field into an array that the element owns.
const ARRAY_FIELD_INSIDE_ELEMENT: &str = "\u{647}\u{64a}\u{643}\u{644} \u{62d}\u{627}\u{648}\u{64a}\u{647} { \u{639}\u{646}\u{627}\u{635}\u{631}: \u{645}\u{635}\u{641}\u{648}\u{641}\u{629}<\u{646}\u{635}> }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = [\u{62d}\u{627}\u{648}\u{64a}\u{647} { \u{639}\u{646}\u{627}\u{635}\u{631}: [\"\u{623}\", \"\u{62c}\"] }];\n    \u{633}[0].\u{639}\u{646}\u{627}\u{635}\u{631}[0] = \"\u{628}\";\n    \u{627}\u{637}\u{628}\u{639}(\u{633}[0].\u{639}\u{646}\u{627}\u{635}\u{631}[0]);\n    \u{627}\u{637}\u{628}\u{639}(\u{633}[0].\u{639}\u{646}\u{627}\u{635}\u{631}[1]);\n}\n";

/// A multi-level field path rooted at an element.
const NESTED_FIELD_THROUGH_ELEMENT: &str = "\u{647}\u{64a}\u{643}\u{644} \u{645}\u{648}\u{642}\u{639} { \u{645}\u{62f}\u{64a}\u{646}\u{647}: \u{646}\u{635} }\n\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635}, \u{645}\u{648}\u{642}\u{639}: \u{645}\u{648}\u{642}\u{639} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\", \u{645}\u{648}\u{642}\u{639}: \u{645}\u{648}\u{642}\u{639} { \u{645}\u{62f}\u{64a}\u{646}\u{647}: \"\u{633}\" } }];\n    \u{645}[0].\u{645}\u{648}\u{642}\u{639}.\u{645}\u{62f}\u{64a}\u{646}\u{647} = \"\u{642}\";\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{645}\u{648}\u{642}\u{639}.\u{645}\u{62f}\u{64a}\u{646}\u{647});\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{627}\u{633}\u{645});\n}\n";

/// A whole aggregate is stored into a field of a boxed element. The box owns
/// the aggregate it replaces, so this also exercises release-on-overwrite.
const STRUCT_FIELD_THROUGH_ELEMENT: &str = "\u{647}\u{64a}\u{643}\u{644} \u{645}\u{648}\u{642}\u{639} { \u{645}\u{62f}\u{64a}\u{646}\u{647}: \u{646}\u{635}, \u{631}\u{645}\u{632}: \u{639}\u{62f}\u{62f} }\n\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635}, \u{645}\u{648}\u{642}\u{639}: \u{645}\u{648}\u{642}\u{639} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\", \u{645}\u{648}\u{642}\u{639}: \u{645}\u{648}\u{642}\u{639} { \u{645}\u{62f}\u{64a}\u{646}\u{647}: \"\u{633}\", \u{631}\u{645}\u{632}: 1 } }];\n    \u{645}[0].\u{645}\u{648}\u{642}\u{639} = \u{645}\u{648}\u{642}\u{639} { \u{645}\u{62f}\u{64a}\u{646}\u{647}: \"\u{642}\", \u{631}\u{645}\u{632}: 2 };\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{645}\u{648}\u{642}\u{639}.\u{645}\u{62f}\u{64a}\u{646}\u{647});\n    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{645}[0].\u{645}\u{648}\u{642}\u{639}.\u{631}\u{645}\u{632});\n    \u{627}\u{637}\u{628}\u{639}(\u{645}[0].\u{627}\u{633}\u{645});\n}\n";

/// Out-of-bounds is a defined abort, never an unchecked write. The marker is
/// ASCII so it cannot collide with the compiler's own Arabic progress output.
const OUT_OF_BOUNDS_ABORT: &str = "\u{647}\u{64a}\u{643}\u{644} \u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \u{646}\u{635} }\n\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [\u{634}\u{62e}\u{635}\u{64a}\u{647} { \u{627}\u{633}\u{645}: \"\u{623}\" }];\n    \u{645}[5].\u{627}\u{633}\u{645} = \"\u{628}\";\n    \u{627}\u{637}\u{628}\u{639}(\"MARKER_UNREACHABLE\");\n}\n";

fn run_program(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    run_program_with_arena(dir, file, src, false)
}

fn run_program_with_arena(dir: &Path, file: &str, src: &str, arena: bool) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    // Run from the cell directory because the compiler writes its executable there.
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        command.args(["--arena", "--dump-gate-report"]);
    }
    let out = command
        .arg(&path)
        .current_dir(dir)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let program_stdout = dir.join("output.stdout");
    if let Ok(stdout) = std::fs::read_to_string(program_stdout) {
        return (format!("{combined}\n{stdout}"), out.status.code());
    }
    (combined, out.status.code())
}

fn printed_lines(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn assert_clean_run(out: &str, code: Option<i32>) {
    assert!(
        !out.contains("0xc0000005") && !out.contains("0xc0000374"),
        "the element store must not touch invalid or freed memory:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the program must compile and run cleanly:\n{out}"
    );
}

// B2 (#68) -- RESTORED operational witnesses, WITH disclosure.
//
// B1 section 13 suspended these five pins as fail-closed witnesses because the
// frozen validator broke the identity window on ANY drop of the handle and
// because [Field,Field] was outside the frozen path slice. B2 now models both
// (frozen decisions D5 = exactly one vacate-on-write of the store destination,
// D6 = at most two field components), so the runtime witnesses are restored:
//
//   * the four in-bounds cells report Accept with an honest `vacates=` tail and
//     print exactly the measured values (debug b2adc6a5 + release 859a6d9a,
//     measure_b2/rows.json);
//   * out-of-bounds became STRONGER than before: a static Reject (rc=1,
//     OGA-ELEMENT-OUT-OF-BOUNDS, no executable, no program output) instead of
//     the previous Unavailable that merely masked the bounds question.
//
// Nothing was weakened: no gate rule, threshold or control changed, and the
// gate-level shape of these decisions is pinned by
// tests/b2_form3_vacate_controls.rs (11 controls). Drop correctness
// (exactly-once destruction) stays owned by OGA-DROP/OGA-DBLFREE.

// The gate report is a separate invocation: it prints the obligation reason
// (with the form2 counters) and does NOT execute the program.
fn run_with_gate_report(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(&path)
        .current_dir(dir)
        .output()
        .expect("run shahin --dump-gate-report");
    (
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        out.status.code(),
    )
}

// Run the artifact the compiler produced and capture what THE PROGRAM prints.
fn artifact_stdout(dir: &Path) -> (bool, String) {
    let exe = std::fs::read_dir(dir).ok().and_then(|rd| {
        rd.filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|path| path.extension().map(|x| x == "exe").unwrap_or(false))
    });
    match exe {
        Some(path) => {
            let out = Command::new(&path)
                .current_dir(dir)
                .output()
                .expect("run the produced artifact");
            (true, String::from_utf8_lossy(&out.stdout).to_string())
        }
        None => (false, String::new()),
    }
}

fn assert_no_memory_crash(out: &str) {
    assert!(
        !out.contains("0xc0000005") && !out.contains("0xc0000374"),
        "the element store must not touch invalid or freed memory:\n{out}"
    );
}

fn printed(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn assert_form2_cell(dir: &Path, file: &str, src: &str, expected: &[&str], form2: &str) {
    // 1. The authority's own verdict + honest counters.
    let (report, report_code) = run_with_gate_report(dir, file, src);
    assert_eq!(
        report_code,
        Some(0),
        "--dump-gate-report must succeed for a certified cell:\n{report}"
    );
    assert!(
        report.contains("[GATE-REPORT] verdict=Accept"),
        "the restored cell must be certified (Accept):\n{report}"
    );
    assert!(
        report.contains(form2),
        "the honest form2 counters must match the measurement:\n{report}"
    );
    // 2. The program the compiler actually produced.
    let (out, code) = run_program(dir, file, src);
    assert_no_memory_crash(&out);
    assert_eq!(
        code,
        Some(0),
        "the certified cell must compile and run cleanly:\n{out}"
    );
    let (has_exe, stdout) = artifact_stdout(dir);
    assert!(
        has_exe,
        "an Accept must produce the executable artifact:\n{out}"
    );
    let got = printed(&stdout);
    let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        got, want,
        "the restored witness must print exactly the measured values:\n{out}"
    );
}

fn assert_form2_static_reject(dir: &Path, file: &str, src: &str, form2: &str) {
    // The bounds rejection happens before any code generation, so one
    // `--dump-gate-report` invocation carries both the verdict and the counters.
    let (report, code) = run_with_gate_report(dir, file, src);
    assert_eq!(
        code,
        Some(1),
        "an out-of-bounds projected store is a static Reject (rc=1):\n{report}"
    );
    assert!(
        report.contains("[OWNERSHIP GATE] REJECT"),
        "the halt must be a gate Reject, not a crash:\n{report}"
    );
    assert!(
        report.contains("OGA-ELEMENT-OUT-OF-BOUNDS"),
        "the named obligation must be the bounds violation:\n{report}"
    );
    assert!(
        report.contains(form2),
        "the honest form2 counters must match the measured verdict:\n{report}"
    );
    assert_no_memory_crash(&report);
    let (has_exe, stdout) = artifact_stdout(dir);
    assert!(
        !has_exe,
        "a static Reject must produce no executable artifact:\n{report}"
    );
    assert!(
        stdout.trim().is_empty(),
        "no program statement may run after a static Reject, got: {stdout:?}\n{report}"
    );
}
#[test]
fn str_field_store_through_element_reaches_the_slot() {
    // B2 restoration. `م[0].اسم = "ب"` emits one release-on-overwrite Drop of
    // the exact destination, which D5 exempts as a vacate; the sibling Int
    // store `م[0].عمر = 9` has no drop. Measured: Accept, validated=2,
    // vacates=1, printed ب then 9.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_form2_cell(
        dir.path(),
        "p0b_field_element.wtd",
        FIELD_THROUGH_ELEMENT,
        &["\u{628}", "9"],
        "form2 candidates=2 checked=2 validated=2 unavailable=0 violations=0 orphans=0 vacates=1",
    );
}

#[test]
fn arena_scalar_field_store_updates_only_the_indexed_element() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program_with_arena(
        dir.path(),
        "p0b_arena_scalar_field.wtd",
        ARENA_SCALAR_FIELD_WRITE,
        true,
    );
    assert_clean_run(&out, code);
    assert!(
        printed_lines(&out)
            .windows(3)
            .any(|lines| lines[0] == "42" && lines[1] == "7" && lines[2] == "2"),
        "Arena must update the selected field while preserving its sibling and other element:\n{out}"
    );
    // B4 (Option B / #21, PREREGISTRATION_B4 §5 — restated WITH disclosure,
    // empirical gate passed first on debug ba9ae886 + release b6a9ec5a):
    // the old pin "0 indexed stores checked" froze the Form-1 literal-init
    // evidence gap. B4 records a Set fact per literal `shahin_array_set`,
    // so the gate now honestly checks the 2 literal stores. Accept and the
    // semantic output 42/7/2 (#22) are preserved; dblfree_violation=0.
    //
    // B1 (PREREGISTRATION_B1 §5 — restated WITH disclosure, empirical gate
    // passed first on the B22-orphan-corrected debug 733d751d + release
    // 37a8d76b): the indexed FIELD write (Form 2, `حسابات[0].رصيد = 42`) is
    // NOW consumed by the gate — const index 0 within length 2, no live-borrow
    // conflict ⇒ validated. Accept and 42/7/2 preserved; the Form-1 count
    // ("2 indexed stores checked") is UNCHANGED (separate form2_* axis).
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept") && out.contains("2 indexed stores checked"),
        "B4: the two literal-init Form-1 stores are checked:\n{out}"
    );
    assert!(
        out.contains("form2 candidates=1 checked=1 validated=1"),
        "B1: the indexed Form-2 field write is now gate evidence and validated:\n{out}"
    );
}

#[test]
fn arena_rejects_nested_field_store_through_indexed_element() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program_with_arena(
        dir.path(),
        "p0b_arena_nested_field_unsupported.wtd",
        NESTED_FIELD_THROUGH_ELEMENT,
        true,
    );
    assert_ne!(
        code,
        Some(0),
        "an unsupported nested indexed-field write must not compile as a copy-out store:\n{out}"
    );
    assert!(
        out.contains("AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED"),
        "the lowering must identify the unsupported projection path:\n{out}"
    );
}

#[test]
fn nested_element_store_reaches_the_inner_array() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "p0b_nested_element.wtd", NESTED_ELEMENT);
    assert_clean_run(&out, code);
    let lines = printed_lines(&out);
    assert!(
        lines.contains(&"\u{628}".to_string()) && lines.contains(&"\u{62c}".to_string()),
        "the inner write must be visible and the sibling row untouched:\n{out}"
    );
}

#[test]
fn str_field_overwrite_through_element_stays_consistent() {
    // B2 restoration. Both Str stores release-on-overwrite their own
    // destination: two legal vacates, validated=2, vacates=2. The literal must
    // win and the sibling field must survive. Measured: Accept, د then 7.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_form2_cell(
        dir.path(),
        "p0b_field_overwrite.wtd",
        FIELD_OVERWRITE_FROM_PLACE_THEN_LITERAL,
        &["\u{62f}", "7"],
        "form2 candidates=2 checked=2 validated=2 unavailable=0 violations=0 orphans=0 vacates=2",
    );
}

#[test]
fn element_field_store_consumes_the_source_binding() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_field_consumes.wtd",
        FIELD_STORE_CONSUMES_BINDING,
    );
    assert_ne!(
        code,
        Some(0),
        "reading a binding after an element field store must be rejected:\n{out}"
    );
    // `م[0].اسم = س` is a struct-field store: the carrier records a transfer for
    // it (its `=` host test accepts a bound identifier or a field destination), so
    // the binding really is consumed. Since WP-L1 the shipping front end reports
    // that itself with the canonical code and stops before lowering, so the
    // gate's English instrument line is no longer printed for it.
    assert!(
        out.contains("[errorE30003]"),
        "the rejection must be the canonical use-after-move code:\n{out}"
    );
}

#[test]
fn array_field_inside_element_store_reaches_the_nested_buffer() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_array_field_element.wtd",
        ARRAY_FIELD_INSIDE_ELEMENT,
    );
    assert_clean_run(&out, code);
    let lines = printed_lines(&out);
    assert!(
        lines.contains(&"\u{628}".to_string()) && lines.contains(&"\u{62c}".to_string()),
        "the nested array slot must change and its sibling must survive:\n{out}"
    );
}

#[test]
fn nested_field_through_element_store_reaches_the_deepest_slot() {
    // B2 restoration. The deep path `م[0].موقع.مدينة = "ق"` is [Field,Field],
    // inside the D6 slice, with one legal vacate. Measured: Accept, validated=1,
    // vacates=1, orphans=0, printed ق then أ. The Arena route still rejects this
    // shape at lowering (AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED).
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_form2_cell(
        dir.path(),
        "p0b_nested_field_element.wtd",
        NESTED_FIELD_THROUGH_ELEMENT,
        &["\u{642}", "\u{623}"],
        "form2 candidates=1 checked=1 validated=1 unavailable=0 violations=0 orphans=0 vacates=1",
    );
}

#[test]
fn aggregate_field_through_element_store_replaces_the_aggregate() {
    // B2 restoration. Storing a whole aggregate into `م[0].موقع` releases the
    // replaced aggregate: one legal vacate, validated=1. Measured: Accept,
    // ق then 2 then أ, sibling name untouched.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_form2_cell(
        dir.path(),
        "p0b_struct_field_element.wtd",
        STRUCT_FIELD_THROUGH_ELEMENT,
        &["\u{642}", "2", "\u{623}"],
        "form2 candidates=1 checked=1 validated=1 unavailable=0 violations=0 orphans=0 vacates=1",
    );
}

#[test]
fn out_of_bounds_str_field_store_is_a_static_reject() {
    // B2 strengthening. `م[5].اسم = "ب"` is now certified past the identity
    // chain (the vacate is legal), so the bounds question is REACHED and
    // answered with counter evidence: Failed / Reject /
    // OGA-ELEMENT-OUT-OF-BOUNDS, violations=1, vacates=0 (a failed fact is
    // never counted as a vacate). The program never runs: MARKER_UNREACHABLE
    // cannot print and no unchecked write occurs.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_form2_static_reject(
        dir.path(),
        "p0b_oob.wtd",
        OUT_OF_BOUNDS_ABORT,
        "form2 candidates=1 checked=1 validated=0 unavailable=0 violations=1 orphans=0 vacates=0",
    );
}
