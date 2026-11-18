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

// B1 (Option B / #21, PREREGISTRATION_B1 §13 — restated WITH disclosure after
// the frozen STOP rule fired; empirical gate measured first on the
// B22-orphan-corrected debug 733d751d + release 37a8d76b).
//
// A Form-2 indexed field store whose effect window contains an UNMODELED
// release-on-overwrite `Drop` of the exact store destination (Str/aggregate
// fields), or whose field path lies outside the frozen `[Field]`/`[Deref,Field]`
// slice (nested `[Field,Field]`), is not certified by the bounded straight-line
// validator. Per frozen decision D3 (fail-closed on unmodeled effects) the gate
// returns Unavailable and the compiler halts (rc=2) with NO executable and NO
// program output. This is a SOUND, intended fail-close, not a gate bug: the
// byte-identical B4 validator already broke the identity window on ANY drop
// (its frozen shadow controls only ever dropped ROOT places, never a projected
// store destination); B1 merely stops hollow-skipping Form 2, closing the
// "Accept with no evidence" hole (CompleteEvidence).
//
// The pre-B1 runtime-lowering witness for these shapes (the stored value reading
// back correctly) is SUSPENDED pending Form-3 (task #68), which will model
// overwrite-release of the exact destination + nested field paths with proven
// evidence — never a fail-open weakening. `--force` does NOT bypass Unavailable
// (measured rc=2 / no exe / no output), so no runtime witness survives on the
// default route. The gate-level out-of-bounds rejection stays covered by the
// B1.2 control `bounds_violation_const_index_out_of_range_is_failed`.
fn assert_form2_fail_closed(out: &str, code: Option<i32>, dir: &Path, form2: &str) {
    assert_eq!(
        code,
        Some(2),
        "the gate must halt fail-closed (rc=2), not run uncertified:\n{out}"
    );
    assert!(
        out.contains("[OWNERSHIP GATE] UNAVAILABLE"),
        "the halt must be the gate's Unavailable, not a crash:\n{out}"
    );
    assert!(
        out.contains("OGA-ELEMENT-BORROW-CONFLICT"),
        "the named obligation must be element access safety:\n{out}"
    );
    assert!(
        out.contains(form2),
        "the honest form2 counters must match the measured verdict:\n{out}"
    );
    assert!(
        !out.contains("0xc0000005") && !out.contains("0xc0000374"),
        "a fail-close must not be a memory crash:\n{out}"
    );
    // The compiler echoes the source in its progress log, so a marker there
    // proves nothing; only the program's own stdout does. A fail-close runs no
    // program statement and emits no executable artifact.
    let program_stdout =
        std::fs::read_to_string(dir.join("output.stdout")).unwrap_or_default();
    assert!(
        program_stdout.trim().is_empty(),
        "no program statement may run after a fail-close, got: {program_stdout:?}\n{out}"
    );
    let has_exe = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .any(|e| e.path().extension().map(|x| x == "exe").unwrap_or(false))
        })
        .unwrap_or(false);
    assert!(
        !has_exe,
        "a fail-close must produce no executable artifact:\n{out}"
    );
}

#[test]
fn str_field_store_through_element_fails_closed_pending_form3() {
    // B1 §13 restatement (was `field_through_element_store_reaches_the_slot`,
    // green in B4 via the hollow Form-2 skip). The Str store `م[0].اسم = "ب"`
    // emits `Drop(handle[Field0])` (release-on-overwrite of the exact destination)
    // immediately before the assign ⇒ `drop-in-window:3:0` ⇒ Unavailable. The
    // sibling Int store `م[0].عمر = 9` IS validated (no drop). Runtime witness
    // (ب/7 reading back) SUSPENDED pending Form-3 (#68); see assert_form2_fail_closed.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "p0b_field_element.wtd", FIELD_THROUGH_ELEMENT);
    assert_form2_fail_closed(
        &out,
        code,
        dir.path(),
        "form2 candidates=2 checked=2 validated=1 unavailable=1 violations=0 orphans=0",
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
fn str_field_overwrite_through_element_fails_closed_pending_form3() {
    // B1 §13 restatement (was `field_overwrite_from_place_then_literal_stays_consistent`,
    // green in B4 via the hollow Form-2 skip). Both Str stores (`م[0].اسم = س`
    // then `= "د`) emit a release-on-overwrite `Drop` of the exact destination ⇒
    // `drop-in-window:3:0` + `drop-in-window:4:0` ⇒ both Unavailable. Runtime
    // witness (د winning over the binding, sibling 7 untouched) SUSPENDED pending
    // Form-3 (#68); see assert_form2_fail_closed.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_field_overwrite.wtd",
        FIELD_OVERWRITE_FROM_PLACE_THEN_LITERAL,
    );
    assert_form2_fail_closed(
        &out,
        code,
        dir.path(),
        "form2 candidates=2 checked=2 validated=0 unavailable=2 violations=0 orphans=0",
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
fn nested_field_through_element_fails_closed_pending_form3() {
    // B1 §13 restatement (was `nested_field_through_element_store_reaches_the_deepest_slot`,
    // green in B4 via the hollow Form-2 skip). The deep path `م[0].موقع.مدينة = "ق"`
    // is `[Field,Field]`, outside the frozen `[Field]`/`[Deref,Field]` slice ⇒
    // `field-path-outside-slice` + two orphan derived sites (no identity record) ⇒
    // Unavailable. Runtime witness (ق deep / أ enclosing) SUSPENDED pending Form-3
    // (#68). Arena already rejects this shape at lowering
    // (AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED, see the arena cell above);
    // see assert_form2_fail_closed.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_nested_field_element.wtd",
        NESTED_FIELD_THROUGH_ELEMENT,
    );
    assert_form2_fail_closed(
        &out,
        code,
        dir.path(),
        "form2 candidates=1 checked=1 validated=0 unavailable=1 violations=0 orphans=2",
    );
}

#[test]
fn aggregate_field_through_element_fails_closed_pending_form3() {
    // B1 §13 restatement (was `struct_field_through_element_store_replaces_the_aggregate`,
    // green in B4 via the hollow Form-2 skip). Storing a whole aggregate into
    // `م[0].موقع` emits a release-on-overwrite `Drop` of the exact destination ⇒
    // `drop-in-window:3:1` ⇒ Unavailable. Runtime witness (ق/2 replacement readable,
    // sibling أ untouched) SUSPENDED pending Form-3 (#68); see assert_form2_fail_closed.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_struct_field_element.wtd",
        STRUCT_FIELD_THROUGH_ELEMENT,
    );
    assert_form2_fail_closed(
        &out,
        code,
        dir.path(),
        "form2 candidates=1 checked=1 validated=0 unavailable=1 violations=0 orphans=0",
    );
}

#[test]
fn out_of_bounds_str_field_store_fails_closed_pending_form3() {
    // B1 §13 restatement (was `out_of_bounds_element_store_aborts_instead_of_writing`,
    // green in B4 via the hollow Form-2 skip). The Str store `م[5].اسم = "ب"` at a
    // constant out-of-range index emits a release-on-overwrite `Drop` of the exact
    // destination ⇒ `drop-in-window:3:0` ⇒ Unavailable, which MASKS the bounds check
    // (the gate refuses to certify the store before reaching the bounds question).
    // The program never runs, so MARKER_UNREACHABLE never prints and no unchecked
    // write occurs. Gate-level out-of-bounds rejection stays covered by the B1.2
    // control `bounds_violation_const_index_out_of_range_is_failed` (Failed/Reject);
    // the runtime "out of bounds" abort for this shape is SUSPENDED pending Form-3
    // (#68); see assert_form2_fail_closed.
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "p0b_oob.wtd", OUT_OF_BOUNDS_ABORT);
    // assert_form2_fail_closed pins the program's own stdout empty, so the
    // echoed-source MARKER_UNREACHABLE never counts as a printed program line.
    assert_form2_fail_closed(
        &out,
        code,
        dir.path(),
        "form2 candidates=1 checked=1 validated=0 unavailable=1 violations=0 orphans=0",
    );
}
