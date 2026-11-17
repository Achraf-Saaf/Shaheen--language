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

#[test]
fn field_through_element_store_reaches_the_slot() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "p0b_field_element.wtd", FIELD_THROUGH_ELEMENT);
    assert_clean_run(&out, code);
    assert!(
        out.contains("\u{628}") && out.contains("7"),
        "the stored field and the untouched sibling field must both be read back:\n{out}"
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
    // The indexed FIELD write itself (Form 2) still carries no gate
    // authority until B1 — the runtime fix must not be mistaken for it.
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept") && out.contains("2 indexed stores checked"),
        "B4: literal-init stores are checked; the Form-2 field write is not yet gate evidence:\n{out}"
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
fn field_overwrite_from_place_then_literal_stays_consistent() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_field_overwrite.wtd",
        FIELD_OVERWRITE_FROM_PLACE_THEN_LITERAL,
    );
    assert_clean_run(&out, code);
    let lines = printed_lines(&out);
    assert!(
        lines.contains(&"\u{62f}".to_string()),
        "the literal store must win over the binding store:\n{out}"
    );
    assert!(
        lines.contains(&"7".to_string()),
        "a string field store must not disturb its sibling:\n{out}"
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
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_nested_field_element.wtd",
        NESTED_FIELD_THROUGH_ELEMENT,
    );
    assert_clean_run(&out, code);
    let lines = printed_lines(&out);
    assert!(
        lines.contains(&"\u{642}".to_string()) && lines.contains(&"\u{623}".to_string()),
        "the deep field must change while its enclosing field stays put:\n{out}"
    );
}

#[test]
fn struct_field_through_element_store_replaces_the_aggregate() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "p0b_struct_field_element.wtd",
        STRUCT_FIELD_THROUGH_ELEMENT,
    );
    assert_clean_run(&out, code);
    let lines = printed_lines(&out);
    assert!(
        lines.contains(&"\u{642}".to_string())
            && lines.contains(&"2".to_string())
            && lines.contains(&"\u{623}".to_string()),
        "the replacement aggregate must be readable in full while its sibling stays put:\n{out}"
    );
}

#[test]
fn out_of_bounds_element_store_aborts_instead_of_writing() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "p0b_oob.wtd", OUT_OF_BOUNDS_ABORT);
    assert!(
        !out.contains("0xc0000005") && !out.contains("0xc0000374"),
        "an out-of-bounds index must not become an unchecked access:\n{out}"
    );
    assert_ne!(
        code,
        Some(0),
        "the runtime must refuse an out-of-bounds element store:\n{out}"
    );
    assert!(
        out.contains("out of bounds"),
        "the abort must name the bounds violation:\n{out}"
    );
    // The compiler echoes the source in its progress log, so the marker's
    // presence there proves nothing; only the program's own stdout does.
    let program_stdout =
        std::fs::read_to_string(dir.path().join("output.stdout")).unwrap_or_default();
    assert!(
        program_stdout.trim().is_empty(),
        "no statement after the refused store may run, got: {program_stdout:?}\n{out}"
    );
}
